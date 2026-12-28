//! Triangle versus a fixed box in the box's own coordinates.
//! A separating plane bounds distance. A second pass gives an actual
//! Euclidean gap only for poses whose clearance was requested.
use crate::design::Point as V;
use std::ops::{Add, Mul, Sub};
#[derive(Clone, Copy, Debug)]
pub struct P(pub V);
impl Add for P {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        Self(std::array::from_fn(|i| self.0[i] + b.0[i]))
    }
}
impl Sub for P {
    type Output = Self;
    fn sub(self, b: Self) -> Self {
        Self(std::array::from_fn(|i| self.0[i] - b.0[i]))
    }
}
impl Mul<f64> for P {
    type Output = Self;
    fn mul(self, t: f64) -> Self {
        Self(self.0.map(|e| e * t))
    }
}
impl P {
    pub fn dot(self, b: P) -> f64 {
        let [x, y, z] = self.0;
        let [u, v, w] = b.0;
        x * u + y * v + z * w
    }
    pub fn len(self) -> f64 {
        self.dot(self).sqrt()
    }
    pub fn cross(self, b: P) -> P {
        let [x, y, z] = self.0;
        let [u, v, w] = b.0;
        P([y * w - z * v, z * u - x * w, x * v - y * u])
    }
    fn abs(self) -> P {
        P(self.0.map(f64::abs))
    }
    fn max(self) -> f64 {
        let [x, y, z] = self.0;
        x.max(y).max(z)
    }
}
pub type Tri = [P; 3];
pub const EPS: f64 = 1e-8;
#[derive(Clone, Copy)]
pub struct Bounds {
    lo: P,
    hi: P,
}
impl Bounds {
    pub fn of(points: &[P]) -> Self {
        let mut lo = points[0].0;
        let mut hi = lo;
        for p in &points[1..] {
            for i in 0..3 {
                lo[i] = lo[i].min(p.0[i]);
                hi[i] = hi[i].max(p.0[i])
            }
        }
        Self {
            lo: P(lo),
            hi: P(hi),
        }
    }
    pub fn corners(self) -> [P; 8] {
        std::array::from_fn(|n| {
            P(std::array::from_fn(|i| {
                if n & (1 << i) == 0 {
                    self.lo.0[i]
                } else {
                    self.hi.0[i]
                }
            }))
        })
    }
    pub fn gap(self, h: P) -> f64 {
        (self.lo - h).max().max((self.hi * (-1.) - h).max())
    }
}
const BASIS: [P; 3] = [P([1., 0., 0.]), P([0., 1., 0.]), P([0., 0., 1.])];
fn projected(t: Tri, n: P, h: P) -> f64 {
    let lengths = n.abs();
    let sum = lengths.0.iter().sum::<f64>();
    if sum == 0. {
        return f64::NEG_INFINITY;
    }
    let [a, b, c] = t.map(|v| v.dot(n));
    (a.min(b).min(c).max(-a.max(b).max(c)) - lengths.dot(h)) / sum
}
/// Smallest uniform change of all three half-extents for intersection.
/// Negative means the surface reaches inside a shrunken box. This is
/// a bound for interval classification, never a physical penetration depth.
pub fn margin(t: Tri, h: P, cutoff: f64) -> f64 {
    let mut m = Bounds::of(&t).gap(h).max((h * (-1.)).max());
    if m >= cutoff {
        return m;
    }
    let [a, b, c] = t;
    m = m.max(projected(t, (b - a).cross(c - a), h));
    for edge in [b - a, c - b, a - c] {
        if m >= cutoff {
            break;
        }
        for axis in BASIS {
            m = m.max(projected(t, edge.cross(axis), h))
        }
    }
    m
}
/// If no surfaces touch, a box inside a closed solid is still obstructed.
pub fn winding([a, b, c]: Tri) -> f64 {
    2. * a.dot(b.cross(c)).atan2(
        a.len() * b.len() * c.len() + a.dot(b) * c.len() + b.dot(c) * a.len() + c.dot(a) * b.len(),
    )
}
fn point_box2(p: P, h: P) -> f64 {
    let r = P((p.abs() - h).0.map(|d| d.max(0.)));
    r.dot(r)
}
/// Squared distance from a segment to a box is a piecewise quadratic.
/// Break where a coordinate crosses a slab boundary, then minimize each piece.
fn segment2(a: P, b: P, h: P) -> f64 {
    let v = b - a;
    let mut ends = [1.; 8];
    ends[0] = 0.;
    let mut n = 2;
    for i in 0..3 {
        if v.0[i] != 0. {
            for s in [-h.0[i], h.0[i]] {
                let q = (s - a.0[i]) / v.0[i];
                if q > 0. && q < 1. {
                    ends[n] = q;
                    n += 1
                }
            }
        }
    }
    ends[..n].sort_unstable_by(f64::total_cmp);
    let mut best = f64::INFINITY;
    for pair in ends[..n].windows(2) {
        let (l, r) = (pair[0], pair[1]);
        let mid = a + v * (0.5 * (l + r));
        let mut d = 0.;
        let mut e = 0.;
        for i in 0..3 {
            if mid.0[i].abs() > h.0[i] {
                d += v.0[i] * v.0[i];
                e += v.0[i] * (a.0[i] - h.0[i].copysign(mid.0[i]))
            }
        }
        let q = if d > 0. { (-e / d).clamp(l, r) } else { l };
        best = best.min(point_box2(a + v * q, h));
    }
    best
}
/// Call only after excluding overlap. Remaining candidates lie on a
/// triangle edge or project a corner of the box into the triangle face.
pub fn gap([a, b, c]: Tri, h: P) -> f64 {
    let mut best = segment2(a, b, h)
        .min(segment2(b, c, h))
        .min(segment2(c, a, h));
    let n = (b - a).cross(c - a);
    let nn = n.dot(n);
    if nn > 0. {
        for p in (Bounds {
            lo: h * (-1.),
            hi: h,
        })
        .corners()
        {
            let height = (p - a).dot(n);
            if height * height < best * nn
                && [(a, b), (b, c), (c, a)]
                    .iter()
                    .all(|&(u, v)| (v - u).cross(p - u).dot(n) >= 0.)
            {
                best = height * height / nn
            }
        }
    }
    best.sqrt()
}
