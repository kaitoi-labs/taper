use super::*;
use crate::mesh::{Sampling, MAX_TRIANGLES};
// Maximum displacement over the unit disk, the larger singular value
// of the two changing section axes.
fn axis_span([_, u, v]: Frame) -> f64 {
    let (a, b) = (dot(u, u), dot(v, v));
    ((a + b + (a - b).hypot(2. * dot(u, v))) * 0.5).sqrt()
}
// On an ellipse, split a strip along the diagonal farther from the
// axis in normalized section coordinates. Its drift then opposes the
// inward chord error. Each quadrant is monotone between samples.
fn outward(a: Frame, b: Frame, p: Pair, q: Pair) -> bool {
    (b[1][0] * a[2][1] - a[1][0] * b[2][1]) * (q[0] * q[0] - p[0] * p[0]) > 0.
}
fn bulge(a: Frame, b: Frame, mut p: Pair, mut q: Pair) -> f64 {
    let dz = b[0][2] - a[0][2];
    if dz == 0. {
        return 0.;
    }
    if !outward(a, b, p, q) {
        std::mem::swap(&mut p, &mut q);
    }
    // Estimate the outward displacement of the diagonal along the
    // surface normal using the implicit ellipse and its gradient.
    [0.25, 0.5, 0.75]
        .into_iter()
        .map(|t| {
            let mut residual = -1.;
            let mut grad = [0.; 3];
            for i in 0..2 {
                let (u, v) = (a[i + 1][i], b[i + 1][i]);
                let r = u + (v - u) * t;
                let x = ((1. - t) * u * p[i] + t * v * q[i]) / r;
                residual += x * x;
                grad[i] = x / r;
                grad[2] -= x * (x * (v - u) + (b[0][i] - a[0][i])) / (r * dz);
            }
            residual / (2. * norm(grad))
        })
        .fold(0., f64::max)
}
fn quad(m: &mut Mesh, [a, b, c, d]: [u32; 4]) {
    m.faces.extend([[a, b, d], [b, c, d]]);
}
fn drift(v: Point, w: Point) -> f64 {
    if dot(v, w) <= 0. {
        return norm(sub(v, w)) / 4.;
    }
    // |(1-u)v + uw|² >= 2u(1-u)(|v||w| + v·w).
    // Bound the kink with u(1-u) <= 1/4.
    norm(cross(v, w)) / (8. * (norm(v) * norm(w) + dot(v, w))).sqrt()
}
// Project a bilinear strip onto a plane with a convex footprint.
// For a split along BD, let A,C be the two projected double areas.
// On the A side, C*u*v <= A*(1-u)*(1-v), so u*v cannot exceed
// A/(sqrt(A)+sqrt(C))². Height error there is u*v times the height of
// C above ABD along the projection axis. The other side gives the
// same bound. Take the worse split since diagonals alternate.
pub(in crate::sweep) fn warp([a, b, c, d]: [Point; 4]) -> f64 {
    let [u, v, w, t] = [sub(b, a), sub(c, b), sub(d, c), sub(a, d)];
    let axial = drift(t, v.map(|x| -x)).min(drift(u, w.map(|x| -x)));
    let axis = cross(sub(c, a), sub(d, b));
    let n = norm(axis);
    if n < 1e-12 {
        return axial;
    }
    let [p, q, r, s] = [cross(t, u), cross(u, v), cross(v, w), cross(w, t)];
    let [i, j, k, l] = [p, q, r, s].map(|x| dot(axis, x) / n);
    if i.min(j).min(k).min(l) <= 1e-12 {
        return axial;
    }
    let scale = (i.sqrt() + k.sqrt()).min(j.sqrt() + l.sqrt());
    axial.min(dot(p, v).abs() / scale.powi(2))
}
impl Route {
    // Let x,y be the second control differences at each end of
    // this interval. With u centered at 1/2 the cubic minus its
    // chord is h² (u²−1/4) (1.5(x+y) + u(y−x)). The two scalar
    // factors peak at 3/8 and sqrt(3)/36, respectively.
    fn bend_error(&self, i: usize, j: usize, t: f64, h: f64) -> f64 {
        let [a, b, c, d] = self.curves[j * self.spans() + i].0;
        let dd = |k: usize| {
            let x = a[k] - 2. * b[k] + c[k];
            let v = d[k] - 2. * c[k] + b[k] - x;
            (2. * x + (2. * (t - i as f64) + h) * v, h * v)
        };
        let ((x, u), (y, v)) = (dd(0), dd(1));
        h * h * (0.375 * x.hypot(y) + 0.048113 * u.hypot(v))
    }
    // Keep the ends of each accepted strip on both rails. A neighbor
    // can request intermediate vertices on the shared rail. Its chord
    // and the exact cubic are each within one bend allowance of the
    // ruled surface, so even such transition triangles have a bound.
    fn reduce(&self, m: &mut Mesh, stations: &[f64], error: f64) -> bool {
        let n = self.corners.len();
        let mut keep = vec![false; stations.len() * n];
        keep[..n].fill(true);
        // A cut reuses the host rim vertices. Keep both rails of every
        // affected strip. Unrelated strips retain their original samples.
        let cut: Vec<_> = (0..n)
            .map(|i| self.pockets.iter().any(|q| q.index(i, n).is_some()))
            .collect();
        let mut lo = 0;
        for (hi, &t) in stations.iter().enumerate().skip(1) {
            if t.fract() != 0. {
                continue;
            }
            for i in 0..n {
                let j = (i + 1) % n;
                let edge = |k: usize| sub(m.vertices[k * n + j], m.vertices[k * n + i]);
                let mut k = lo;
                while k < hi {
                    let mut p = k + 1;
                    while !cut[i] && p < hi && p - k < 5 {
                        let mut d = drift(edge(k), edge(p + 1));
                        if self.is_fair() {
                            let u = stations[k];
                            let h = stations[p + 1] - u;
                            let a = |j| self.bend_error(u as usize, j, u, h);
                            d += 2. * a(i).max(a(j));
                        }
                        if d > error {
                            break;
                        }
                        p += 1;
                    }
                    keep[p * n + i] = true;
                    keep[p * n + j] = true;
                    k = p;
                }
            }
            lo = hi;
        }
        if keep.iter().all(|x| *x) {
            return false;
        }
        let mut remap: Vec<u32> = (0..m.vertices.len() as u32).collect();
        for i in 0..n {
            let mut a = 0;
            for b in 1..stations.len() {
                if keep[b * n + i] {
                    for k in a + 1..b {
                        let target = if stations[k] - stations[a] < stations[b] - stations[k] {
                            a
                        } else {
                            b
                        };
                        remap[k * n + i] = (target * n + i) as u32;
                    }
                    a = b;
                }
            }
        }
        m.faces.retain_mut(|f| {
            *f = f.map(|v| remap[v as usize]);
            let [a, b, c] = *f;
            a != b && b != c && a != c
        });
        true
    }
    fn is_oval(&self) -> bool {
        self.corners.is_empty() && self.crown.is_none()
    }
    // For a ruled strip, the error across a diagonal is at most one
    // quarter of the change in the edge vector. This term matters on a
    // twisting ribbon even when the centerline is perfectly straight.
    fn deviation(&self, t: f64, h: f64, ring: &[Pair], project: bool) -> Pair {
        let a = self.frame(t);
        let b = self.frame(t + h);
        let linear = || {
            // Along a linear loft, intersect the two triangles at the same
            // fraction u of the span. This gives a broken line between the
            // exact endpoints. Its kink differs by u(1-u)(v-w) from the
            // corresponding point on the straight section edge. Since the
            // endpoint edge vectors have positive dot product the projection
            // stays inside that edge. Only perpendicular drift matters.
            let edge = |frame, p: Pair, q: Pair| sub(Self::point(frame, q), Self::point(frame, p));
            ring.iter()
                .zip(ring.iter().cycle().skip(1))
                .enumerate()
                .map(|(i, (&p, &q))| {
                    if self.is_oval() && self.wall_gap == 0. && !project {
                        return bulge(a, b, p, q);
                    }
                    let (v, w) = if let Source::Sections(rows) = &self.source {
                        let side = |s| {
                            sub(
                                self.station(rows, s, (i + 1) % ring.len()),
                                self.station(rows, s, i),
                            )
                        };
                        (side(t), side(t + h))
                    } else {
                        (edge(a, p, q), edge(b, p, q))
                    };
                    drift(v, w)
                })
                .fold(0., f64::max)
        };
        if !self.is_fair() && !matches!(self.source, Source::Guided(_)) {
            return [linear(), 0.];
        }
        if let Source::Sections(rows) = &self.source {
            let i = (t as usize).min(rows.len() - 2);
            let bend = |j| self.bend_error(i, j, t, h);
            return [linear(), (0..ring.len()).map(bend).fold(0., f64::max)];
        }
        let delta: Frame = std::array::from_fn(|i| sub(b[i], a[i]));
        let worst = |d: Frame| {
            if self.is_oval() {
                norm(d[0]) + axis_span(d)
            } else {
                ring.iter()
                    .map(|&v| norm(Self::point(d, v)))
                    .fold(0., f64::max)
            }
        };
        // A changing outline can slide along its own edge. Charge only
        // the transverse kink plus curvature, not the tangential motion.
        let twist = if self.is_fair() {
            4. * linear()
        } else if self.is_oval() {
            // The same projection as on a loft, along the strip this
            // time. Axial edges stay within a ball of radius span
            // about the center chord. Below 45 degrees each pair
            // is acute and the projection stays on the segment.
            let span = axis_span(delta);
            let length = norm(delta[0]);
            let drift = if project && span < 0.69 * length {
                let u = unit(delta[0]);
                let normal = delta.map(|v| sub(v, u.map(|x| x * dot(u, v))));
                // Rotating the projection away from the center chord
                // costs at most span * sin(angle).
                span.min(axis_span(normal) + span * span / length)
            } else {
                span
            };
            2. * (PI / ring.len() as f64).sin() * drift
        } else {
            let error = |k: f64| {
                let at = |frame, uv: Pair| Self::point(frame, uv.map(|x| x * k));
                ring.iter()
                    .zip(ring.iter().cycle().skip(1))
                    .map(|(&p, &q)| warp([at(a, p), at(a, q), at(b, q), at(b, p)]))
                    .fold(0., f64::max)
            };
            4. * error(1.).max(if self.core > 0. { error(self.core) } else { 0. })
        };
        [
            0.,
            twist * 0.25
                + [0.25, 0.5, 0.75]
                    .into_iter()
                    .map(|w| {
                        let mid = self.frame(t + h * w);
                        worst(std::array::from_fn(|i| {
                            std::array::from_fn(|j| mid[i][j] - a[i][j] - w * delta[i][j])
                        }))
                    })
                    .fold(0., f64::max),
        ]
    }
    pub(crate) fn mesh(&self, n: usize, sag: Option<f64>, mode: Sampling) -> Result<Mesh> {
        if self.is_spline() {
            return self.spline_mesh(n, sag, mode, &[]);
        }
        self.sample_rails(n, sag, mode, 4)?
            .ok_or_else(|| "route volume failed to converge".into())
    }
    // Exhausting the volume retries can also mean that the transverse
    // spacing needs refinement. Propagate other failures immediately.
    pub(super) fn sample_rails(
        &self,
        n: usize,
        sag: Option<f64>,
        mode: Sampling,
        attempts: usize,
    ) -> Result<Option<Mesh>> {
        let compact = matches!(mode, Sampling::Compact | Sampling::Assembly);
        let oval = self.is_oval();
        let loft = !self.is_fair() && !matches!(self.source, Source::Guided(_));
        // Equal chord lengths on a hollow oval approximately cancel
        // the area lost to polygons on the two sides of the material.
        let separate = compact && sag.is_some() && oval && !loft && self.core > 0.;
        // The same perimeter samples are scaled on both walls. Bound the
        // drift of the connecting triangles separately from perimeter sag.
        let wall = if self.wall_gap > 0. {
            0.4 * self.wall_gap
        } else {
            f64::INFINITY
        };
        let mut tol = sag.unwrap_or(wall);
        // Authored polygons have no perimeter to refine. Start any volume
        // retries at the effective longitudinal budget.
        if !self.corners.is_empty() {
            tol = tol.min(wall);
        }
        // On a small guided polygon the first few chord budgets can all
        // select the same stations. Allow two finer passes along the path.
        let retries = if !self.corners.is_empty() && matches!(self.source, Source::Guided(_)) {
            2
        } else {
            usize::from(separate || self.wall_gap > 0.)
        };
        // A loose absolute chord can leave a small rounded loft with
        // only its authored stations for several passes. Give these
        // lofts a final, size-relative pass. Reserve about half the
        // volume allowance for the 56-sided section (0.21% area loss).
        let fair_oval = oval && self.is_fair() && matches!(self.source, Source::Levels(_));
        let passes = attempts + retries;
        for attempt in 0..passes + usize::from(fair_oval) {
            if attempt == passes {
                tol = tol.min(0.002 * self.volume.cbrt());
            }
            let mut ring = self.corners.clone();
            let split = separate && attempt == 0;
            let balanced = matches!(mode, Sampling::Assembly)
                && oval
                && self.core == 0.
                && sag.is_some()
                && attempt == 0
                && match &self.source {
                    Source::Guided(_) => true,
                    // A long fair rail can spend more samples around its
                    // section than along the entire spine. Keep straight
                    // stock and returning walls on the inscribed grid.
                    Source::Levels(v) => {
                        self.wall_gap == 0.
                            && if loft {
                                v.windows(2).all(|w| w[0][..2] != w[1][..2])
                            } else {
                                self.centers.windows(2).any(|p| p[0] != p[1])
                                    && v.iter().all(|&[w, h, _]| {
                                        v[self.spans()][2] - v[0][2] > 8. * w.max(h)
                                    })
                            }
                    }
                    _ => false,
                };
            let mut sparse_loft = false;
            let mut inner = vec![];
            let ruled = matches!(self.source, Source::Sections(_));
            let mut error = tol * if ruled { 0.997 } else { 0.92 };
            if let (Some(c), Source::Levels(levels)) = (self.crown, &self.source) {
                let radius = levels.iter().map(|p| p[0].max(p[1])).fold(0., f64::max) * 0.5;
                error *= 0.5;
                ring = c.ring(n, radius, sag.map(|_| error))?;
            } else if oval {
                let radius = match &self.source {
                    Source::Guided(_) | Source::Sections(_) => {
                        self.sizes.into_iter().flatten().fold(0., f64::max)
                    }
                    Source::Levels(v) => v.iter().map(|p| p[0].max(p[1])).fold(0., f64::max),
                } * 0.5;
                let count = if sag.is_some() {
                    // A 40-gon loses 0.41% of section area. On a volume
                    // retry reserve half the tolerance for path curvature.
                    let budget = if loft { 2. * tol } else { tol };
                    let minimum = if balanced {
                        // Narrow ellipses turn quickly at the ends of the long
                        // axis. Keep their dihedral angles under the default
                        // crease where the original 40 samples allowed it.
                        let sides = |w: f64, h: f64| (9. * w.max(h) / w.min(h)).ceil() as usize;
                        match &self.source {
                            Source::Levels(v) => v.iter().map(|&[w, h, _]| sides(w, h)).max(),
                            _ => self.sizes.iter().map(|&[w, h]| sides(w, h)).max(),
                        }
                        .unwrap()
                        // Reserve half the chord for strip drift on sparse rings.
                        .max((PI * (radius / tol).sqrt()).ceil() as usize)
                        .clamp(20, 40)
                    } else if split {
                        32
                    } else if attempt == usize::from(separate) {
                        40
                    } else {
                        56
                    };
                    ((PI * (radius / budget).sqrt()).ceil() as usize)
                        .max(minimum)
                        .next_multiple_of(4)
                } else {
                    n
                };
                if count > 512 {
                    return Err("oval route exceeds 512 segments".into());
                }
                let circle = |n: usize| {
                    (0..n)
                        .map(|i| {
                            let (s, c) = (TAU * i as f64 / n as f64).sin_cos();
                            [c, s]
                        })
                        .collect::<Vec<_>>()
                };
                ring = circle(count);
                // Equal area on a sparse ellipse. Four extrema remain exact.
                // Eight edges meet an extremum, the rest scale at both ends.
                if balanced && count < 40 {
                    sparse_loft = matches!(self.source, Source::Levels(_));
                    let n = count as f64;
                    let area = TAU / (TAU / n).sin();
                    let f = area / (4. + (16. + (n - 8.) * area).sqrt());
                    // Check the moving section again at the wider envelope.
                    // A close approach falls back to the inscribed polygon.
                    if let Source::Guided(plan) = &self.source {
                        let reach = radius * f;
                        if validate(&plan.poles, reach, Some((self.guide, [[reach; 2]; 2])))
                            .is_err()
                        {
                            continue;
                        }
                    }
                    for (i, v) in ring.iter_mut().enumerate() {
                        if i % (count / 4) != 0 {
                            *v = v.map(|x| x * f);
                        }
                    }
                    // For 20..36 points f < 1.011. The outward shift is
                    // smaller than the inscribed sag. The projection bound
                    // below can grow by at most the square of this scale.
                    error /= f * f;
                }
                if (!loft || sparse_loft) && sag.is_some() {
                    let sagitta = |n: usize| radius * (1. - (PI / n as f64).cos());
                    let mut lost = sagitta(count);
                    if split {
                        // The inner chord may not be longer than the outer
                        // one. This keeps the same twist bound for both.
                        let k = ((PI * (radius * self.core / tol).sqrt())
                            .max(count as f64 * self.core)
                            .ceil() as usize)
                            .max(12)
                            .next_multiple_of(4);
                        lost = lost.max(self.core * sagitta(k));
                        if k < count {
                            inner = circle(k);
                        }
                    }
                    error -= lost;
                }
            }
            error = error.min(wall);
            let limit = MAX_TRIANGLES / (2 * ring.len() * if self.core > 0. { 2 } else { 1 });
            let mut stations = vec![0.];
            for span in 0..self.spans() {
                let land = matches!(&self.source,Source::Levels(v) if v[span][2]==v[span+1][2])
                    || matches!(&self.source,Source::Sections(v) if v[span][0][2]==v[span+1][0][2]);
                if self.rolled || land {
                    // Authored accuracy already fixes the rings. Each quad is planar.
                    stations.push(span as f64 + 1.);
                    continue;
                }
                if sag.is_none() && self.wall_gap == 0. {
                    let n = match self.source {
                        Source::Sections(_) if self.is_fair() => n.div_ceil(8).max(3),
                        Source::Sections(_) => n.div_ceil(16),
                        Source::Levels(_) if self.is_fair() => n.div_ceil(8).max(3),
                        Source::Levels(_) => 1,
                        Source::Guided(_) => n,
                    };
                    stations.extend((1..=n).map(|i| span as f64 + i as f64 / n as f64));
                    continue;
                }
                if let Some(grid) = &self.grid {
                    let [twist, bend] = grid.spans[span];
                    // twist/n + bend/n² <= error. Include both sides of a split.
                    let n = ((twist + twist.hypot((4. * bend * error).sqrt())) / (2. * error))
                        .ceil()
                        .max(1.) as usize;
                    if n > limit.saturating_sub(stations.len()) {
                        return Err("trimmed loft mesh budget exceeded".into());
                    }
                    stations.extend((1..=n).map(|i| span as f64 + i as f64 / n as f64));
                    continue;
                }
                let mut t = span as f64;
                let end = t + 1.;
                let lip = self.is_fair() && self.curves[span].turns_into_rim();
                let mut h = 1_f64;
                if sag.is_none() && (self.is_fair() || ruled) {
                    h = 1.
                        / (if self.is_fair() {
                            n.div_ceil(8).max(3)
                        } else {
                            n.div_ceil(16)
                        }) as f64;
                }
                while t < end {
                    if stations.len() >= limit || h < 1e-10 {
                        return Err("route mesh budget exceeded".into());
                    }
                    // Start lips on six intervals. The end tangents are known.
                    // Refine further to satisfy the chord budget.
                    if lip {
                        h = h.min(1. / 6.);
                    }
                    h = h.min(end - t);
                    // A short remainder creates a ring of slivers. Divide
                    // the remaining run before checking either interval.
                    if self.is_spline() && sag.is_some() && h < end - t && end - t < 1.45 * h {
                        h = 0.5 * (end - t);
                    }
                    let [kink, bend] =
                        self.deviation(t, h, &ring, split || sparse_loft || (balanced && !loft));
                    let d = kink + bend;
                    if d <= error && self.is_fair() && self.crown.is_some() && !lip {
                        let dz = (self.frame(t + h)[0][2] - self.frame(t)[0][2]) / h;
                        if self.curves[span].turns_sharply(t - span as f64, h, dz, &ring) {
                            h *= 0.5;
                            continue;
                        }
                    }
                    if d <= error {
                        t += h;
                        if lip && end - t < 1e-10 {
                            t = end;
                        }
                        stations.push(t)
                    }
                    // A strip can twist and bend at the same time.
                    // Predict the next step by solving the linear plus
                    // quadratic error estimate, then verify it above.
                    let factor = if ruled {
                        1.994 * error / (kink + kink.hypot((4. * bend * error).sqrt()))
                    } else {
                        0.94 * (error / d).sqrt()
                    };
                    h *= factor.clamp(0.1, 2.);
                }
            }
            if stations.len() > limit {
                return Err("route mesh budget exceeded".into());
            }
            let mut steps = 0;
            for q in &self.pockets {
                steps = steps.max(q.steps(n, sag.map(|_| tol))?);
            }
            let reduce =
                ruled && self.grid.is_none() && sag.is_some() && stations.len() > self.spans() + 1;
            let m = self.connect(
                &stations,
                &ring,
                if inner.is_empty() { &ring } else { &inner },
                steps,
                reduce.then_some(error),
                if sag.is_some() { mode } else { Sampling::Grid },
            )?;
            // A short turn may miss the volume test by a fraction.
            // Try a proportional correction before halving its allowance.
            let loss = (m.volume() / self.volume - 1.).abs();
            if sparse_loft && (loss > 0.0048 || (loft && m.faces.len() >= 80 * (self.spans() + 1)))
            {
                // If extra stations cost the saving, use the original 40-side
                // plan with its full retry budget. Compact never balances.
                return self.sample_rails(n, sag, Sampling::Compact, 4);
            }
            if sag.is_none() || loss <= 0.0048 {
                return Ok(Some(m));
            }
            // For a ruled patch the signed volume bias from choosing a
            // diagonal is proportional to the square of the span. Split in
            // equal halves so the alternating diagonals cancel it exactly.
            if attempt == 0
                && ruled
                && !self.is_fair()
                && !self.rolled
                && 2 * stations.len() - 1 <= limit
            {
                let mut halves = vec![0.];
                for w in stations.windows(2) {
                    if self.wall_gap == 0. || self.frame(w[0])[0][2] != self.frame(w[1])[0][2] {
                        halves.push(0.5 * (w[0] + w[1]));
                    }
                    halves.push(w[1]);
                }
                let paired = self.connect(&halves, &ring, &ring, steps, None, Sampling::Grid)?;
                if (paired.volume() / self.volume - 1.).abs() <= 0.0048 {
                    return Ok(Some(paired));
                }
            }
            if !split {
                tol *= if oval && matches!(&self.source,Source::Guided(path) if path.twist != 0) {
                    // A small section can rotate far within a loose chord
                    // target. Leave room for the 56-sided ring on retry.
                    (0.002 / loss).clamp(0.04, 0.5)
                } else if self.rim().is_some() && attempt == 0 {
                    (0.0043 / loss).clamp(0.25, 0.85)
                } else {
                    0.5
                };
            }
        }
        Ok(None)
    }
    fn connect(
        &self,
        stations: &[f64],
        ring: &[Pair],
        inner: &[Pair],
        steps: usize,
        error: Option<f64>,
        mode: Sampling,
    ) -> Result<Mesh> {
        let mut m = Mesh::default();
        let n = ring.len() as u32;
        if let Some(q) = self.pockets.first().filter(|q| q.lift.is_some()) {
            q.patch(self, &mut m, n, stations, steps, &mut Default::default())?;
            return Ok(m);
        }
        let sheets = self.sheets();
        let [lo, hi] = pocket::Pocket::range(sheets[0]);
        let hollow = self.core > 0.;
        let count = inner.len() as u32;
        let step = if hollow { n + count } else { n };
        let ellipse_loft = self.corners.is_empty()
            && self.crown.is_none()
            && matches!(self.source, Source::Levels(_));
        let mut previous = self.frame(stations[0]);
        for (k, &t) in stations.iter().enumerate() {
            let frame = self.frame(t);
            let base = k as u32 * step;
            for (j, scale) in [1., self.core]
                .into_iter()
                .take(1 + usize::from(hollow))
                .enumerate()
            {
                let ring = if j == 0 { ring } else { inner };
                for (i, &v) in ring.iter().enumerate() {
                    m.vertices.push(match &self.source {
                        Source::Sections(rows) => self.station(rows, t, i),
                        _ => Self::point(frame, v.map(|x| x * scale)),
                    });
                    if k > 0 {
                        let a = base + j as u32 * n;
                        let (b, c) = (a + i as u32, a + (i as u32 + 1) % ring.len() as u32);
                        if !sheets[0].is_empty()
                            && m.vertices[b as usize][2] >= lo
                            && m.vertices[(b - step) as usize][2] <= hi
                            && sheets.iter().any(|s| {
                                s.first().is_some_and(|q| {
                                    q.index(i, ring.len()).is_some()
                                        || s.len() > 1
                                            && (i == (q.edge + q.width) % ring.len()
                                                || (i + 1) % ring.len() == q.edge)
                                })
                            })
                        {
                            continue;
                        }
                        // A single diagonal direction biases the volume of
                        // a twisted strip. Alternate by station and mirror
                        // the same split on the inner wall.
                        let mut face = [b - step, c - step, c, b];
                        let flip = if ellipse_loft {
                            outward(previous, frame, v, ring[(i + 1) % ring.len()])
                        } else {
                            // Opposite windings of a shared strip must use
                            // the same physical diagonal.
                            (k % 2 == 0)
                                ^ self
                                    .grid
                                    .as_ref()
                                    .is_some_and(|g| g.band && i + 1 >= ring.len() / 2)
                        };
                        if flip {
                            face.rotate_left(1);
                        }
                        if j != 0 {
                            face.swap(1, 3);
                        }
                        quad(&mut m, face);
                    }
                }
            }
            previous = frame;
        }
        let top = (stations.len() as u32 - 1) * step;
        if hollow && count != n {
            // Advance the edge whose midpoint comes next in angle.
            let (mut i, mut j) = (0, 0);
            while i < n || j < count {
                let (a, b) = (i % n, n + j % count);
                let [x, y, z] = if (2 * i + 1) * count <= (2 * j + 1) * n {
                    i += 1;
                    [a, i % n, b]
                } else {
                    j += 1;
                    [a, n + j % count, b]
                };
                m.faces.extend([[x, z, y], [top + x, top + y, top + z]]);
            }
        } else if hollow {
            for i in 0..n {
                let j = (i + 1) % n;
                quad(&mut m, [i, i + n, j + n, j]);
                quad(&mut m, [i, j, j + n, i + n].map(|x| x + top));
            }
        } else if self.open_foot() {
            for i in 0..n {
                let j = (i + 1) % n;
                quad(&mut m, [i, top + i, top + j, j]);
            }
        } else if self.planar_caps {
            for i in [0, top] {
                crate::turn::prism::planar_end(&mut m, i..i + n, i != 0)?;
            }
        } else {
            use crate::turn::prism::Fan;
            // Reserve space at both ends. Fixed sampling can concentrate
            // every surface column on a single pole, even on a tiny tip.
            let room = m.faces.len() + 4 * n as usize <= MAX_TRIANGLES;
            let fixed = room && mode == Sampling::Grid;
            let refine = match &self.source {
                Source::Levels(_)
                    if room
                        && mode == Sampling::Assembly
                        && !self.corners.is_empty()
                        && self.pockets.is_empty() =>
                {
                    Some(Fan::Outline)
                }
                Source::Sections(_) if error.is_some() => Some(Fan::Adaptive),
                Source::Sections(_) if fixed && self.is_spline() => Some(Fan::FixedLoft),
                Source::Levels(_) if fixed && self.is_fair() && self.corners.is_empty() => {
                    Some(Fan::FixedLoft)
                }
                _ => None,
            }
            .filter(|_| n >= 64);
            for (i, t) in [(0, stations[0]), (top, *stations.last().unwrap())] {
                let center = m.vertices.len() as u32;
                m.vertices.push(self.frame(t)[0]);
                for j in 0..n {
                    let (a, b) = (i + j, i + (j + 1) % n);
                    m.faces.push(if i == 0 {
                        [center, b, a]
                    } else {
                        [center, a, b]
                    });
                }
                if let Some(kind) = refine {
                    let start = m.faces.len() - n as usize;
                    crate::turn::prism::refine_fan(&mut m, start, i != 0, kind)
                }
            }
        }
        if !sheets[0].is_empty() {
            let mut links = pocket::Seams::default();
            links.walls.resize_with(sheets[0].len(), Default::default);
            for side in sheets {
                match side {
                    [] => (),
                    [q] => q.patch(self, &mut m, n, stations, steps, &mut links.walls[0])?,
                    [q, ..] => q.sheet(self, &mut m, n, stations, steps, &mut links)?,
                }
            }
        }
        // A full rail retry must keep the same end triangulation. Skip only
        // wall reduction, after the original cap refinement has run.
        if (mode != Sampling::FullRails && error.is_some_and(|e| self.reduce(&mut m, stations, e)))
            || sheets[0].len() > 1
            || sheets
                .iter()
                .any(|side| side.first().is_some_and(|q| q.width > 1))
        {
            crate::sweep::compact(&mut m)
        }
        Ok(m)
    }
}
