//! Windows live on the parameter grid, through both skins at matching (u,v).
//! Keep each cubic face intact. The rim and the ruled return share the same
//! polynomial curves, independently of the preview resolution.
use super::*;
mod mesh;
use crate::turn::integrate;

type Uv = [f64; 2];
#[derive(Clone, Copy)]
pub(super) struct Window {
    pub lo: Uv,
    pub hi: Uv,
    pub round: f64,
}

#[derive(Clone, Copy)]
struct Arc([Uv; 3]);
impl Arc {
    fn at(self, t: f64) -> Uv {
        self.sample(t, t)
    }
    fn sample(self, s: f64, t: f64) -> Uv {
        let [a, b, c] = self.0;
        std::array::from_fn(|i| {
            if a[i] == c[i] && b[i] == a[i] {
                a[i]
            } else {
                (1. - s) * ((1. - t) * a[i] + t * b[i]) + s * ((1. - t) * b[i] + t * c[i])
            }
        })
    }
    fn breaks(self) -> Vec<f64> {
        let [a, b, c] = self.0;
        let mut out = vec![0., 1.];
        for i in 0..2 {
            // Split at both crossings of a knot, even if the arc doubles back.
            let (l, r) = (a[i].min(b[i]).min(c[i]), a[i].max(b[i]).max(c[i]));
            for k in l.ceil() as usize..=r.floor() as usize {
                roots([a[i], b[i], c[i]].map(|x| x - k as f64), |t| {
                    if t > 1e-10 && t < 1. - 1e-10 {
                        out.push(t);
                    }
                });
            }
        }
        out.sort_by(f64::total_cmp);
        out.dedup_by(|a, b| (*a - *b).abs() < 1e-10);
        out
    }
    fn piece(self, a: f64, b: f64) -> ([usize; 2], Self) {
        let ij = self.at((a + b) * 0.5).map(|x| x.floor() as usize);
        let local = |[u, v]: Uv| [u - ij[0] as f64, v - ij[1] as f64];
        (
            ij,
            Self([
                local(self.at(a)),
                local(self.sample(a, b)),
                local(self.at(b)),
            ]),
        )
    }
}

// Zeros of a scalar quadratic Bezier. Use the well-conditioned root
// first and the product of roots for the other.
fn roots([a, b, c]: [f64; 3], mut take: impl FnMut(f64)) {
    let d = b * b - a * c;
    if d < 0. {
        return;
    }
    let q = a - b + d.sqrt().copysign(a - b);
    let k = a - 2. * b + c;
    if q != 0. {
        take(a / q);
    }
    if k != 0. {
        take(q / k);
    }
}

fn cross2(a: Uv, b: Uv) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

// Clip the box against each inward half-plane to find the polygon
// kernel. Any interior point sees the whole contour, including an elbow
// whose bounding-box center lies outside the opening.
fn kernel(p: &[Uv]) -> Result<Uv> {
    let edges = || p.iter().copied().zip(p.iter().copied().cycle().skip(1));
    if edges().all(|(a, b)| cross2(a, b) > 1e-8) {
        return Ok([0.; 2]);
    }
    let mut region = vec![[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]];
    for (a, b) in edges() {
        let side = |q: Uv| cross2([b[0] - a[0], b[1] - a[1]], [q[0] - a[0], q[1] - a[1]]);
        let old = std::mem::take(&mut region);
        for (&x, &y) in old.iter().zip(old.iter().cycle().skip(1)) {
            let (u, v) = (side(x), side(y));
            if u >= 0. {
                region.push(x);
            }
            if (u < 0. && v > 0.) || (u > 0. && v < 0.) {
                region.push(std::array::from_fn(|k| x[k] + (y[k] - x[k]) * u / (u - v)));
            }
        }
        if region.len() < 3 {
            return Err(
                "sheet outline needs a counterclockwise loop visible from a single interior point"
                    .into(),
            );
        }
    }
    Ok(std::array::from_fn(|k| {
        region.iter().map(|v| v[k]).sum::<f64>() / region.len() as f64
    }))
}

pub(super) type Contour = (Vec<Uv>, Uv);
pub(super) fn normalize(profile: &[[Length; 2]]) -> Result<Contour> {
    if profile.is_empty() {
        return Ok((vec![], [0.; 2]));
    }
    if !(3..=32).contains(&profile.len()) {
        return Err("sheet outline needs 3 to 32 vertices".into());
    }
    let mut p: Vec<_> = profile.iter().map(|q| q.map(Length::mm)).collect();
    for i in 0..2 {
        let lo = p.iter().map(|q| q[i]).fold(f64::INFINITY, f64::min);
        let hi = p.iter().map(|q| q[i]).fold(f64::NEG_INFINITY, f64::max);
        if lo == hi {
            return Err("sheet outline needs width and height".into());
        }
        for q in &mut p {
            q[i] = 2. * (q[i] - lo) / (hi - lo) - 1.;
        }
    }
    // Monotone polar angle and exactly one turn prevent crossed spokes.
    let center = kernel(&p)?;
    let local = |v: Uv| [v[0] - center[0], v[1] - center[1]];
    let mut turns = 0;
    for (&a, &b) in p.iter().zip(p.iter().cycle().skip(1)) {
        let (a, b) = (local(a), local(b));
        if cross2(a, b) <= 1e-8 {
            return Err("sheet outline must run counterclockwise with every edge visible from one interior point".into());
        }
        turns += usize::from(a[1] <= 0. && b[1] > 0.);
    }
    if turns != 1 {
        return Err("sheet outline must wind once".into());
    }
    Ok((p, center))
}

impl Window {
    fn center(&self, pole: Uv) -> Uv {
        std::array::from_fn(|k| {
            ((self.lo[k] + self.hi[k]) + pole[k] * (self.hi[k] - self.lo[k])) * 0.5
        })
    }
    fn arcs(self, outline: &[Uv]) -> Vec<Arc> {
        let [x, y] = self.lo;
        let [u, v] = self.hi;
        let plain = [[x, y], [u, y], [u, v], [x, v]];
        let profile: Vec<Uv> = outline
            .iter()
            .map(|q| {
                std::array::from_fn(|i| self.lo[i] + (q[i] + 1.) * 0.5 * (self.hi[i] - self.lo[i]))
            })
            .collect();
        let corners = if outline.is_empty() {
            &plain[..]
        } else {
            &profile
        };
        let n = corners.len();
        let cut = |i: usize, j: usize| {
            std::array::from_fn(|k| {
                if self.round == 1. {
                    (corners[i][k] + corners[j][k]) * 0.5
                } else {
                    corners[i][k] + self.round * 0.5 * (corners[j][k] - corners[i][k])
                }
            })
        };
        let mut out = vec![];
        for i in 0..n {
            let j = (i + 1) % n;
            if self.round < 1. {
                let (a, b) = (cut(i, j), cut(j, i));
                out.push(Arc([a, [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5], b]));
            }
            if self.round > 0. {
                out.push(Arc([cut(j, i), corners[j], cut(j, (j + 1) % n)]));
            }
        }
        out
    }
}

// Blend two degree-n Bernstein curves by a degree-d parameter. There are
// d=2 variable coordinates on a rounded corner and just one linear
// coordinate on a straight. Composition yields degree 12 or degree 3.
fn blend(a: &[Point], b: &[Point], w: [f64; 3], d: usize) -> Vec<Point> {
    if w[0] == w[2] && w[1] == w[0] {
        return a.iter().zip(b).map(|(&l, &r)| mix(l, r, w[0])).collect();
    }
    let n = a.len() - 1;

    let k = (n + d) as f64;
    (0..=n + d)
        .map(|i| {
            let x = i as f64;
            let y = k - x;
            let f = if d == 1 {
                [y / k, x / k, 0.]
            } else {
                [y * (y - 1.), 2. * x * y, x * (x - 1.)].map(|v| v / (k * (k - 1.)))
            };
            let mut p = [0.; 3];
            for j in i.saturating_sub(n)..=i.min(d) {
                let q = mix(a[i - j], b[i - j], w[j * 2 / d]);
                p = std::array::from_fn(|h| p[h] + f[j] * q[h]);
            }
            p
        })
        .collect()
}
fn restrict(net: [[Point; 4]; 4], arc: Arc, d: usize) -> Vec<Point> {
    let curve = |mut v: Vec<Vec<Point>>, w| {
        for _ in 0..3 {
            v = v.windows(2).map(|z| blend(&z[0], &z[1], w, d)).collect();
        }
        v.pop().unwrap()
    };
    let rows = net.map(|r| curve(r.map(|p| vec![p]).to_vec(), arc.0.map(|s| s[0])));
    curve(Vec::from(rows), arc.0.map(|s| s[1]))
}

pub(crate) struct TrimEdge {
    pub contours: [Vec<Point>; 2],
    pub knots: Vec<f64>,
}
impl Sheet {
    pub(super) fn opening(&self, index: usize) -> Window {
        let w = self.windows[index % self.windows.len()];
        let tile = index / self.windows.len();
        // Keep the pitch rational until the final conversion, even at the seam.
        let scale = 100 * self.tiles as usize;
        let spans = self.grid.spans();
        let rows = self.grid.rows - 1;
        let u = ((100 * tile + w[0] as usize) * spans + scale * (spans - self.origin))
            % (scale * spans);
        let width = (100 + w[2] as usize - w[0] as usize) % 100 * spans;
        Window {
            lo: [
                u as f64 / scale as f64,
                (w[1] as usize * rows) as f64 / 100.,
            ],
            hi: [
                (u + width) as f64 / scale as f64,
                (w[3] as usize * rows) as f64 / 100.,
            ],
            round: w[4] as f64 / 100.,
        }
    }

    pub(super) fn check_windows(&mut self) -> Result<()> {
        if self.tiles != 1 && (self.tiles < 2 || self.windows.is_empty()) {
            return Err("tiles needs at least two repeats of a window".into());
        }
        if self.opening_count() > MAX_WINDOWS {
            return Err("a sheet admits at most 64 openings, including repeats".into());
        }
        if self.windows.is_empty() {
            return if self.window_outline().is_empty() {
                Ok(())
            } else {
                Err("sheet outline needs a window".into())
            };
        }
        if !self.fair {
            return Err("use fair(yes) for sheet windows".into());
        }
        for (i, &[a, b, c, d, r]) in self.windows.iter().enumerate() {
            if a == 0
                || a >= 100
                || c == 0
                || c >= 100
                || a == c
                || (a > c && !self.closed())
                || b == 0
                || b >= d
                || d >= 100
                || r > 100
            {
                return Err(format!("window {} needs bounds inside 0..100, increasing v and rounding in 0..100. Only closed sheets may wrap in u",i+1));
            }
        }
        if self.closed() {
            // Reindex the periodic basis, never the authored surface or trim.
            // Prefer the existing seam pair, then the most balanced free pair.
            let n = self.grid.cols;
            let clear: Vec<_> = (0..n)
                .filter(|i| {
                    self.windows.iter().all(|&[a, _, b, _, _]| {
                        let x = (100 * i * self.tiles as usize) % (100 * n);
                        let (l, r) = (a as usize * n, b as usize * n);
                        if l < r {
                            x < l || x > r
                        } else {
                            x > r && x < l
                        }
                    })
                })
                .collect();
            if clear.len() < 2 {
                return Err("sheet needs two clear column lines outside all window bounds".into());
            }
            let mut best = n;
            for (k, &a) in clear.iter().enumerate() {
                for &b in &clear[k + 1..] {
                    let error = (b - a).abs_diff(n / 2);
                    if error < best {
                        best = error;
                        self.origin = a;
                        self.split = b - a;
                    }
                }
            }
            if self.origin != 0 {
                for row in self.points.chunks_exact_mut(n) {
                    row.rotate_left(self.origin);
                }
            }
        }
        for i in 0..self.opening_count() {
            let a = self.opening(i);
            // A broad corner can span over half a turn even when its two
            // straight sides are visible. Keep radial meshing single-valued.
            let (outline, pole) = self.contour(i);
            if !outline.is_empty() && a.round > 0. {
                let c = a.center(*pole);
                let local = |p: Uv| std::array::from_fn(|k| p[k] - c[k]);
                if a.arcs(outline)
                    .iter()
                    .any(|arc| cross2(local(arc.0[0]), local(arc.0[2])) <= 1e-14)
                {
                    return Err(format!(
                        "window {} loses angular order, reduce rounding",
                        i + 1
                    ));
                }
            }
            for j in 0..i {
                let b = self.opening(j);
                if (0..2).all(|k| a.lo[k] <= b.hi[k] && b.lo[k] <= a.hi[k]) {
                    return Err(format!(
                        "window {} touches or overlaps window {}",
                        i + 1,
                        j + 1
                    ));
                }
            }
        }
        Ok(())
    }
    pub(crate) fn trims(&self) -> impl Iterator<Item = (usize, Vec<TrimEdge>)> + '_ {
        (0..self.opening_count()).map(|index| {
            let area = self.opening(index);
            let side = usize::from(self.closed() && area.lo[0] > self.split as f64);
            let edges = area
                .arcs(&self.contour(index).0)
                .into_iter()
                .map(|arc| {
                    let knots = arc.breaks();
                    let [a, b, c] = arc.0;
                    let degree = if (0..2).all(|i| (a[i] + c[i]) * 0.5 == b[i]) {
                        1
                    } else {
                        2
                    };
                    let mut contours = [vec![], vec![]];
                    for t in knots.windows(2) {
                        let ([i, j], part) = arc.piece(t[0], t[1]);
                        for (out, net) in contours.iter_mut().zip(self.block(i, j)) {
                            let p = restrict(net, part, degree);
                            out.pop();
                            out.extend(p);
                        }
                    }
                    TrimEdge { contours, knots }
                })
                .collect();
            (side, edges)
        })
    }

    // Green's theorem. Integrate -dx times a primitive in v. Split at
    // every knot, including those in the interior of the window.
    pub(super) fn removed(&self) -> f64 {
        let mut total = 0.;
        for index in 0..self.opening_count() {
            let win = self.opening(index);
            for arc in win.arcs(&self.contour(index).0) {
                if arc.0.iter().all(|p| p[0] == arc.0[0][0]) {
                    continue;
                }
                for pair in arc.breaks().windows(2) {
                    let ([i, j], seg) = arc.piece(pair[0], pair[1]);
                    let [a, b, c] = seg.0;
                    for row in win.lo[1].floor() as usize..=j {
                        let block = self.block(i, row);
                        let bottom = (win.lo[1] - row as f64).max(0.);
                        let f = |s| {
                            let [u, v] = seg.at(s);
                            let top = if row == j { v } else { 1. };
                            let dx = 2. * ((b[0] - a[0]) * (1. - s) + (c[0] - b[0]) * s);
                            dx * integrate(bottom, top, |v| fair::density(&block, u, v))
                        };
                        total -= if a[1] == c[1] && a[1] == b[1] {
                            integrate(0., 1., f)
                        } else {
                            (0..4)
                                .map(|k| integrate(k as f64 / 4., (k + 1) as f64 / 4., f))
                                .sum()
                        };
                    }
                }
            }
        }
        total
    }
}
