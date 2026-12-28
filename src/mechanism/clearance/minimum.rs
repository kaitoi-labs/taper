//! Optional Euclidean margins for sweeps. Reuse the collision walk and its work limits.
use super::{
    axes, cylinder, guard, Collider, Coverage, Distance, Kind, Limit, Motion, Pair, Placed, State,
    Value, P, TOL,
};
use crate::mechanism::travel::GAP_TOL;
use serde_json::json;

impl Placed {
    // Vectors from each vertex to its closest point in the other box.
    fn directions(&self, other: &Self) -> [P; 8] {
        std::array::from_fn(|mask| {
            let mut d = self.center - other.center;
            for (i, axis) in self.axes.iter().enumerate() {
                let h = self.half.0[i];
                d = d + *axis * if mask & (1 << i) == 0 { h } else { -h };
            }
            let mut v = d;
            for (axis, h) in other.axes.iter().zip(other.half.0) {
                v = v - *axis * d.dot(*axis).clamp(-h, h);
            }
            v
        })
    }
}

struct Bounds {
    stationary: bool,
    lower: f64,  // Whole interval
    sample: f64, // Best of the midpoint and endpoints
    fraction: f64,
    upper: f64, // Whole interval
}

// The shortest segment is normal to a face, perpendicular to both
// edges, or incident on a vertex. SAT axes alone miss diagonal gaps.
pub(super) fn closest(a: &Placed, b: &Placed) -> Distance {
    if a.shape == Collider::Cylinder || b.shape == Collider::Cylinder {
        return cylinder::distance(a, b);
    }
    let offset = a.center - b.center;
    let mut best = (0., P([0.; 3]));
    for dir in axes(a, b).chain(a.directions(b)).chain(b.directions(a)) {
        let len = dir.len();
        if len == 0. {
            continue;
        }
        let u = dir * (1. / len);
        let d = offset.dot(u);
        let separation = d.abs() - a.support(u) - b.support(u);
        if separation > best.0 {
            best = (separation, u * d.signum());
        }
    }
    Distance {
        lower: best.0,
        upper: best.0,
        axis: best.1,
    }
}

impl Motion<'_> {
    // Bound a vertex's departure from the chord joining its endpoints.
    // A hinge with half-angle w adds at most w² r / 2 for the midpoint
    // vertex and w times the child's displacement for the rotating offset.
    // place() already accumulates both w r and that displacement in radius.
    // Slides are affine. A single hinge preserves the axial projection.
    fn bend(&self, path: &[usize], dt: f64, u: P) -> f64 {
        path.iter()
            .filter(|&&i| self.plans[i].kind == Kind::Hinge)
            .map(|&i| {
                let w = (self.to[i] - self.from[i]).to_radians().abs() * dt;
                if path.len() == 1 {
                    w * P(self.axes[i].u).cross(u).len()
                } else {
                    w
                }
            })
            .sum()
    }

    fn distance(&self, pair: &Pair<'_>, t: f64, dt: f64) -> Bounds {
        let at = |t, dt| {
            (
                self.place(pair.a.0, pair.a.1, t, dt),
                self.place(pair.b.0, pair.b.1, t, dt),
            )
        };
        let (a, b) = at(t, dt);
        let d = closest(&a, &b);
        let u = d.axis;
        let gap = d.upper.max(0.);
        let mut eps = guard(&a, &b);
        let mut lower = d.lower;
        let mut witness = (gap, t);
        let mut upper = gap + (a.drift - b.drift).len() + a.radius + b.radius;
        let wa = self.bend(pair.a.1, dt, u);
        let wb = self.bend(pair.b.1, dt, u);
        let translation = a.radius == 0. && b.radius == 0.;
        // A fixed separating direction bounds the gap between the two
        // chords. With translation alone distance is convex, so the
        // larger endpoint distance also bounds it from above.
        if translation {
            upper = gap;
        }
        for edge in [t - dt, t + dt] {
            let (x, y) = at(edge, 0.);
            eps = eps.max(guard(&x, &y));
            lower = lower.min((x.center - y.center).dot(u) - x.support(u) - y.support(u));
            let d = closest(&x, &y).upper.max(0.);
            if d < witness.0 {
                witness = (d, edge);
            }
            if translation {
                upper = upper.max(d);
            }
        }
        lower -= wa * a.radius + wb * b.radius;
        Bounds {
            // Pure axial spin can leave both shapes fixed. Refining the time
            // interval then cannot tighten a skew projection.
            stationary: translation
                && (a.drift - b.drift).len() == 0.
                && (a.shape == Collider::Cylinder || b.shape == Collider::Cylinder),
            lower: (lower - eps).max(0.),
            sample: witness.0 + eps,
            fraction: witness.1,
            upper: upper + eps,
        }
    }
}

pub(super) struct Search<'a> {
    limit: &'a Limit,
    progress: [f64; 2],
    parts: Option<[&'a str; 2]>,
    fraction: f64,
    upper: f64,
    lower: f64,
}

impl<'a> Search<'a> {
    pub fn new(limit: &'a Limit) -> Self {
        Self {
            limit,
            progress: [1., 0.],
            parts: None,
            fraction: 0.,
            upper: f64::INFINITY,
            lower: f64::INFINITY,
        }
    }

    fn sample(&mut self, motion: &Motion<'_>, pair: &Pair<'a>, t: f64, dt: f64) -> Bounds {
        let bounds = motion.distance(pair, t, dt);
        if bounds.sample < self.upper {
            self.upper = bounds.sample;
            self.fraction = bounds.fraction;
            self.parts = Some(pair.parts);
        }
        bounds
    }

    pub fn cover(&mut self, motion: &Motion<'_>, pair: &Pair<'a>, budget: usize) -> Coverage {
        let result = Coverage::subdivide(1., TOL, budget, |t, dt| {
            let b = self.sample(motion, pair, t, dt);
            let required = self.limit.mm;
            let state = if b.lower >= required {
                State::Clear
            } else if b.upper < required {
                State::Blocked
            } else {
                State::Unresolved
            };
            // Prove the threshold even if the distance estimate is already
            // within tolerance. Exact ties inside the numerical guard need review.
            let at_limit = b.upper - b.lower <= 3. * super::EPS;
            if !b.stationary
                && 2. * dt > TOL
                && (b.lower + GAP_TOL < self.upper || (state == State::Unresolved && !at_limit))
            {
                return None;
            }
            // Enclose every possible minimizer without keeping the leaves.
            // Discard older cells only when even their best bound loses.
            if b.lower <= self.upper {
                if self.lower > self.upper {
                    self.progress = [t - dt, t + dt];
                } else {
                    self.progress[0] = self.progress[0].min(t - dt);
                    self.progress[1] = self.progress[1].max(t + dt);
                }
            }
            self.lower = self.lower.min(b.lower);
            Some(state)
        });
        if result.exhausted {
            self.lower = 0.;
            self.progress = [0., 1.];
        }
        result
    }

    pub fn state(&self) -> State {
        if self.upper < self.limit.mm {
            State::Blocked
        } else if self.lower >= self.limit.mm {
            State::Clear
        } else {
            State::Unresolved
        }
    }

    pub fn report(&self) -> Value {
        json!({
            "required_mm": self.limit.mm, "between": self.limit.between,
            "lower_mm": self.lower, "upper_mm": self.upper,
            "progress": self.progress, "state": self.state(),
            "converged": self.upper - self.lower <= GAP_TOL,
            "witness": self.parts.map(|parts| json!({"parts":parts,"fraction":self.fraction}))
        })
    }
}
