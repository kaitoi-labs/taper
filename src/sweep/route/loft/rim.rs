//! Interpolate the walls independently, leaving a planar land between them.
//! A lip is a cubic quarter turn in section size and height. On noncircular
//! sections its setback is measured on the axes, not along a surface normal.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::sweep::route) enum Bend {
    Straight,
    Outer,
    Inner,
}

const K: f64 = 0.5522847498307936; // 4/3 tan(pi/8)

impl Bend {
    // Fraction of the signed height and its derivative.
    pub(in crate::sweep::route) fn height(self, t: f64) -> (f64, f64) {
        if self == Self::Straight {
            return (t, 1.);
        }
        let inner = self == Self::Inner;
        let u = if inner { 1. - t } else { t };
        let v = 1. - u;
        let h = u * (3. * K * v * v + u * (3. * v + u));
        (
            if inner { 1. - h } else { h },
            3. * v * (K * v + 2. * (1. - K) * u),
        )
    }

    pub(super) fn parameter(self, h: f64) -> f64 {
        if self == Self::Straight || h <= 0. || h >= 1. {
            return h;
        }
        let (mut lo, mut hi) = (0., 1.);
        for _ in 0..32 {
            let t = (lo + hi) * 0.5;
            if self.height(t).0 < h {
                lo = t
            } else {
                hi = t
            }
        }
        (lo + hi) * 0.5
    }
}

pub(super) fn walls(
    levels: &mut Vec<Point>,
    centers: &mut Vec<Pair>,
    top: usize,
    r: f64,
) -> Result<(Vec<Cubic>, f64)> {
    if r > 0. && r < 0.001 {
        return Err("rim setback must be at least 1um".into());
    }
    let hollow = top + 1 < levels.len();
    let z = levels[top][2];
    for i in top..=top + usize::from(hollow) {
        levels[i][2] -= r;
        if levels[i][2] <= levels[if i == top { i - 1 } else { i + 1 }][2] {
            return Err("rim setback must fit inside the last height interval of each wall".into());
        }
    }
    let mut outer = Cubic::through(&levels[..=top], centers);
    let mut inner = Cubic::through(&levels[top + 1..], &[]);
    if r > 0. {
        let end = outer.last_mut().unwrap();
        end.0[2] = end.0[3];
        if let Some(start) = inner.first_mut() {
            start.0[1] = start.0[0];
        }
    }
    // Restrict each pair of overlapping cubics to their common height
    // interval. Positive differences at all four poles certify clearance
    // between stations as well, even when the two break sets differ.
    let mut gap = f64::INFINITY;
    for (i, a) in outer.iter().enumerate() {
        for (j, b) in inner.iter().enumerate() {
            let k = j + top + 1;
            let low = levels[i][2].max(levels[k + 1][2]);
            let high = levels[i + 1][2].min(levels[k][2]);
            if low >= high {
                continue;
            }
            for (h, delta) in [(low, high - low), (high, low - high)] {
                let poles = |c: &Cubic, n: usize| {
                    let dz = levels[n + 1][2] - levels[n][2];
                    let u = (h - levels[n][2]) / dz;
                    let (v, d) = (c.at(u), c.derivative(u));
                    [0, 1].map(|m| [v[m], v[m] + delta * d[m] / (3. * dz)])
                };
                for (x, y) in poles(a, i)
                    .into_iter()
                    .flatten()
                    .zip(poles(b, k).into_iter().flatten())
                {
                    gap = gap.min(x - y);
                }
                if gap < 1e-8 {
                    return Err("cannot certify loft wall clearance. Increase the gap or add a matching level".into());
                }
            }
        }
    }
    let mut a = outer.last().unwrap().0[3];
    let b = inner.first().map(|c| c.0[0]).unwrap_or_default();
    let land = |a: [f64; 4], v: [f64; 4]| {
        let pole = |u: f64| std::array::from_fn(|i| a[i] + u * (v[i] - a[i]));
        Cubic([a, pole(1. / 3.), pole(2. / 3.), v], Bend::Straight)
    };
    if r > 0. {
        let turn = |mut v: [f64; 4], amount: f64| {
            let mut q = v;
            for i in 0..2 {
                q[i] += amount * (1. - K);
                v[i] += amount;
            }
            (q, v)
        };
        let (q, t) = turn(a, -2. * r);
        if t[0].min(t[1]) < 0.001 {
            return Err("rim consumes the top face".into());
        }
        outer.push(Cubic([a, a, q, t], Bend::Outer));
        a = t;
        levels.insert(top + 1, [a[0], a[1], z]);
        if !centers.is_empty() {
            centers.push([a[2], a[3]]);
        }
        if hollow {
            let (q, t) = turn(b, 2. * r);
            if a[0] - t[0] < 0.001 || a[1] - t[1] < 0.001 {
                return Err("two rim setbacks must leave a flat strip on both axes".into());
            }
            outer.push(land(a, t));
            outer.push(Cubic([t, q, b, b], Bend::Inner));
            levels.insert(top + 2, [t[0], t[1], z]);
        }
    } else if hollow {
        outer.push(land(a, b));
    }
    outer.append(&mut inner);
    Ok((outer, gap))
}
