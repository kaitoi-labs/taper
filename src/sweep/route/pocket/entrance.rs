//! Certify one visible chain, then split each side of the opening where
//! its ray changes supporting face. These events drive both exports.
use super::*;

// A strip lies outside a tool when both bounding rails are on the
// same side for the full interval. Compare corresponding Bernstein
// poles in the tool frame so a leaning port can follow a leaning rail.
#[derive(Clone, Copy)]
struct Hull {
    left: bool,
    right: bool,
    near: f64,
    far: f64,
}
impl Hull {
    fn new(points: impl Iterator<Item = (Pair, Pair)>) -> Self {
        let mut v = Self {
            left: true,
            right: true,
            near: f64::INFINITY,
            far: f64::NEG_INFINITY,
        };
        for ([x, y], [l, h]) in points {
            v.left &= x < l - 1e-5;
            v.right &= x > h + 1e-5;
            v.near = v.near.min(y);
            v.far = v.far.max(y);
        }
        v
    }
}

pub(super) fn locate(r: &Route, host: &[Vec<Point>], cuts: &[Pocket]) -> Result<(usize, usize)> {
    let q = &cuts[0];
    let n = host[0].len();
    let poles = |j| {
        q.spans
            .clone()
            .flat_map(move |a| (0..if r.is_fair() { 4 } else { 2 }).map(move |k| (a, j, k)))
    };
    let rail = |j| poles(j).map(|(a, i, k)| q.local(r.section_pole(host, a, i, k)));
    let direction: Vec<_> = (0..n)
        .map(|i| {
            // A single connected increasing sheet must carry every opening.
            let span = rail(i).zip(rail((i + 1) % n)).map(|(a, b)| b[0] - a[0]);
            if span.clone().all(|d| d >= 1e-6) {
                1
            } else if q.through && span.clone().all(|d| d <= -1e-6) {
                -1
            } else {
                0
            }
        })
        .collect();
    let fail = if q.through {
        "pierce needs opposing visible walls. Narrow the outline or rotate the projection"
    } else {
        "pocket needs one continuous visible side with the floor strictly inside. Narrow the opening, reduce the fillet or move the floor"
    };
    let start = direction.iter().position(|&x| x != 1).ok_or(fail)?;
    let certify = |tight: bool| -> Result<_> {
        let mut active = vec![false; n];
        let mut left = vec![true; n];
        let mut right = vec![true; n];
        let mut test = |v: &[Hull]| -> Result<()> {
            for i in 0..n {
                let (a, b) = (v[i], v[(i + 1) % n]);
                left[i] &= a.left;
                right[i] &= a.right;
                if (a.left && b.left) || (a.right && b.right) {
                    continue;
                }
                // Ignore the opposite side. For a through cut it is
                // certified separately in the reversed tool frame.
                let behind = if q.through {
                    direction[i] < 0
                } else {
                    a.near.min(b.near) > q.floor + 1e-5
                };
                if behind {
                    continue;
                }
                let depth_limit = q.floor - q.radius + q.lift.unwrap_or(0.).min(0.) - 1e-5;
                if direction[i] != 1 || (!q.through && a.far.max(b.far) >= depth_limit) {
                    return Err(fail.into());
                }
                active[i] = true;
            }
            Ok(())
        };
        let mut bounds = Vec::with_capacity(n);
        if tight {
            // Each pair of rows is already split at every host knot.
            for w in cuts.iter().flat_map(|c| c.rows.windows(2)) {
                let (z, u) = (w[0][0], w[1][0]);
                let level = host.partition_point(|row| row[0][2] <= z) - 1;
                bounds.clear();
                for j in 0..n {
                    let points = r.rail_span(host, level, j, z, u);
                    bounds.push(Hull::new(points.into_iter().enumerate().map(
                        |(k, [x, y])| {
                            let [_, l, h] = interpolate(w[0], w[1], z + (u - z) * k as f64 / 3.);
                            (q.local([x, y, z]), [l, h])
                        },
                    )));
                }
                test(&bounds)?;
            }
        } else {
            let rows = || cuts.iter().flat_map(|p| p.rows.iter());
            let l = rows().map(|p| p[1]).fold(f64::INFINITY, f64::min);
            let h = rows().map(|p| p[2]).fold(f64::NEG_INFINITY, f64::max);
            bounds.extend((0..n).map(|j| Hull::new(rail(j).map(|p| (p, [l, h])))));
            test(&bounds)?;
        }
        let mut ids = (1..n).map(|i| (start + i) % n).filter(|&j| active[j]);
        let edge = ids.next().ok_or("pocket misses the wall")?;
        let last = ids.next_back().unwrap_or(edge);
        let width = (last + n - edge) % n + 1;
        if !left[edge]
            || !right[(edge + width) % n]
            || (0..width).any(|k| direction[(edge + k) % n] != 1)
        {
            return Err(fail.into());
        }
        Ok((edge, width))
    };
    // Try the inexpensive common envelope before checking each tool.
    certify(false).or_else(|_| certify(true))
}

impl Pocket {
    pub(super) fn split(&mut self, r: &Route) -> Result<()> {
        if self.width == 1 {
            return Ok(());
        }
        let mut out = vec![self.rows[0]];
        let mut zs = vec![];
        for w in self.rows.windows(2) {
            let (a, b) = (w[0], w[1]);
            for i in 1..self.width {
                let samples = [0., 1. / 3., 2. / 3., 1.].map(|t| {
                    let z = a[0] + (b[0] - a[0]) * t;
                    let [_, l, h] = interpolate(a, b, z);
                    let x = self.rail(r, i, z)[0];
                    [x - l, x - h]
                });
                for j in 0..2 {
                    crossings(samples.map(|p| p[j]), |v| zs.push(a[0] + v * (b[0] - a[0])));
                }
            }
            zs.sort_by(f64::total_cmp);
            for z in zs.drain(..) {
                if z - out.last().unwrap()[0] > EPS && b[0] - z > EPS {
                    out.push(interpolate(a, b, z));
                }
            }
            out.push(b);
            if out.len() > 2048 {
                return Err("too many face crossings in one opening".into());
            }
        }
        self.rows = out;
        Ok(())
    }
}

// The distance from a straight tool edge to a projected rail is cubic
// between host knots. Isolate monotone intervals before bisection so a
// double crossing is retained even when the endpoint signs agree.
fn crossings([a, b, c, d]: [f64; 4], mut emit: impl FnMut(f64)) {
    let u = 4.5 * (-a + 3. * b - 3. * c + d);
    let v = 4.5 * (2. * a - 5. * b + 4. * c - d);
    let w = d - a - u - v;
    let eval = |x: f64| ((u * x + v) * x + w) * x + a;
    let mut knots = [1.; 3];
    let disc = v * v - 3. * u * w;
    if disc > 0. {
        let q = -v - disc.sqrt().copysign(v);
        for (slot, k) in knots.iter_mut().zip([q / (3. * u), w / q]) {
            if k > 0. && k < 1. {
                *slot = k
            }
        }
        knots.sort_by(f64::total_cmp);
    }
    let mut start = 0.;
    for end in knots {
        let (mut l, mut h) = (start, end);
        let (p, t) = (eval(l), eval(h));
        if p.abs() > 1e-10 && t.abs() > 1e-10 && p * t < 0. {
            for _ in 0..52 {
                let m = (l + h) * 0.5;
                if eval(m) * p > 0. {
                    l = m
                } else {
                    h = m
                }
            }
            emit((l + h) * 0.5);
        }
        start = end;
    }
}
