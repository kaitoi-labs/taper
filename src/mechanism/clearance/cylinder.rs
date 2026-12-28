//! Distances for a finite, flat-ended cylinder against a cylinder or box.
//! Projecting the cylinder centre onto the other shape and back solves the
//! parallel case directly. At skew angles iterate, keeping independent bounds.
use super::{Collider, Distance, Placed, EPS, P};

impl Placed {
    // Nearest point on the closed solid and radius of a contained ball there.
    fn project(&self, point: P) -> (P, f64) {
        let [x, y, z] = self.axes.map(|axis| (point - self.center).dot(axis));
        let [w, d, h] = self.half.0;
        let (u, v, inside) = match self.shape {
            Collider::LocalBounds => (
                x.clamp(-w, w),
                y.clamp(-d, d),
                (w - x.abs()).min(d - y.abs()),
            ),
            Collider::Cylinder => {
                let r = (x * x + y * y).sqrt();
                let scale = if r > w { w / r } else { 1. };
                (x * scale, y * scale, w - r)
            }
        };
        let p = self.center + self.axes[0] * u + self.axes[1] * v + self.axes[2] * z.clamp(-h, h);
        (p, inside.min(h - z.abs()).max(0.))
    }
}

pub(super) fn distance(a: &Placed, b: &Placed) -> Distance {
    let (a, b, sign) = if a.shape == Collider::Cylinder {
        (a, b, 1.)
    } else {
        (b, a, -1.)
    };
    let mut best = Distance {
        lower: 0.,
        upper: f64::INFINITY,
        axis: P([0.; 3]),
    };
    let mut probe = a.center;
    let mut previous = a.center;
    for i in 0..32 {
        // Only points inside the opposite solid can certify penetration.
        // The extrapolated probe is only a search hint.
        let (y, _) = b.project(probe);
        let (x, depth_a) = a.project(y);
        let (z, depth_b) = b.project(x);
        let v = x - z;
        let gap = v.len();
        let depth = depth_a.max(depth_b);
        best.upper = best.upper.min(if depth > 0. { -depth } else { gap });
        if gap <= EPS || best.upper <= 0. {
            break;
        }
        // A separating plane proves a lower bound. Two feasible points
        // give an upper bound even if the iteration runs out of work.
        let u = v * (1. / gap);
        let separation = (a.center - b.center).dot(u) - a.support(u) - b.support(u);
        if separation > best.lower {
            best.lower = separation;
            best.axis = u * sign;
        }
        if best.upper - best.lower <= EPS {
            break;
        }
        probe = x + (x - previous) * (i as f64 / (i + 3) as f64);
        previous = x;
    }
    best
}
