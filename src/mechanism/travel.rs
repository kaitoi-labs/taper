//! Adaptive bounds for a single revolute or prismatic joint. Work in
//! fixture space, with a fresh transform at each pose (no frame stepping).
use super::{
    plan::Kind,
    query::{self, Bounds, EPS, P},
};
use crate::{frame::Frame, mesh::Mesh};
use serde::Serialize;
#[derive(Clone, Copy)]
pub struct Fixed {
    pub center: P,
    pub frame: Frame,
    pub half: P,
}
#[derive(Clone, Copy)]
pub struct Joint {
    pub origin: P,
    pub axis: P,
    pub kind: Kind,
}
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Clear,
    Blocked,
    Unresolved,
}
#[derive(Serialize)]
pub struct Span {
    pub lo: f64,
    pub hi: f64,
    pub state: State,
}
#[derive(Default)]
pub struct Coverage {
    pub spans: Vec<Span>,
    pub exhausted: bool,
    pub queries: usize,
}
impl Coverage {
    fn push(&mut self, lo: f64, hi: f64, state: State) {
        if let Some(last) = self.spans.last_mut() {
            if last.state == state {
                last.hi = hi;
                return;
            }
        }
        self.spans.push(Span { lo, hi, state })
    }
}
pub struct Sweep<'a> {
    joint: Joint,
    half: P,
    vertices: Vec<P>,
    faces: &'a [[u32; 3]],
    corners: [P; 8],
    speed: f64,
}
impl<'a> Sweep<'a> {
    pub fn new(mesh: &'a Mesh, frame: Frame, fixed: &Fixed, j: Joint) -> Self {
        let local = |p: P| P(fixed.frame.axes.map(|v| p.dot(P(v))));
        let joint = Joint {
            origin: local(j.origin - fixed.center),
            axis: local(j.axis),
            kind: j.kind,
        };
        let vertices: Vec<_> = mesh
            .vertices
            .iter()
            .map(|&v| local(P(frame.point(v)) - fixed.center))
            .collect();
        let corners = Bounds::of(&vertices).corners();
        let speed = match j.kind {
            Kind::Slide => 1.,
            Kind::Hinge => corners
                .iter()
                .map(|&v| joint.axis.cross(v - joint.origin).len().to_radians())
                .fold(0., f64::max),
        };
        Self {
            joint,
            half: fixed.half,
            vertices,
            faces: &mesh.faces,
            corners,
            speed,
        }
    }
    fn transform(&self, q: f64) -> impl Fn(P) -> P {
        let Joint { origin, axis, kind } = self.joint;
        let (s, c) = q.to_radians().sin_cos();
        move |v| match kind {
            Kind::Slide => v + axis * q,
            Kind::Hinge => {
                let r = v - origin;
                origin + r * c + axis.cross(r) * s + axis * (axis.dot(r) * (1. - c))
            }
        }
    }
    // An early out means the pair is separated beyond the caller's threshold.
    // A fixture enclosed by a moving solid can miss every triangle.
    fn query(&self, q: f64, threshold: f64, measure: bool) -> Option<f64> {
        let pose = self.transform(q);
        if Bounds::of(&self.corners.map(&pose)).gap(self.half) > threshold {
            return None;
        }
        let points: Vec<_> = self.vertices.iter().copied().map(pose).collect();
        let bounds = Bounds::of(&points).gap(self.half);
        if bounds > threshold {
            return None;
        }
        let mut best = f64::INFINITY;
        for f in self.faces {
            let t = f.map(|i| points[i as usize]);
            let m = query::margin(t, self.half, best);
            if m >= best {
                continue;
            }
            if measure && m <= 0. {
                return Some(0.);
            }
            if !measure && m < -threshold {
                return Some(m);
            }
            best = best.min(if measure { query::gap(t, self.half) } else { m });
        }
        if best > 0. && bounds <= 0. {
            let angle = self
                .faces
                .iter()
                .map(|f| query::winding(f.map(|i| points[i as usize])))
                .sum::<f64>()
                .abs();
            let turns = angle / (4. * std::f64::consts::PI);
            if !turns.is_finite() || (turns - turns.round()).abs() > 1e-5 {
                return Some(f64::NAN);
            }
            if turns > 0.5 {
                return Some(if measure { 0. } else { -best });
            }
        }
        Some(best)
    }
    // Signed margin distinguishes true endpoint contact from shallow overlap.
    pub fn contact_at(&self, q: f64) -> bool {
        self.query(q, EPS, false).is_some_and(|m| m.abs() <= EPS)
    }
    pub fn gap(&self, q: f64, limit: f64) -> Option<f64> {
        self.query(q, limit, true)
    }
    pub fn cover(&self, limit: f64, tol: f64, budget: usize) -> Coverage {
        let mut out = Coverage::default();
        if self.axial_gap() > EPS {
            out.push(0., limit, State::Clear);
            return out;
        }
        Coverage::subdivide(limit, tol, budget, |mid, half| {
            let radius = self.speed * half + EPS;
            let m = self.query(mid, radius, false).unwrap_or(f64::INFINITY);
            if m > radius {
                Some(State::Clear)
            } else if m < -radius {
                Some(State::Blocked)
            } else if !m.is_finite() {
                Some(State::Unresolved)
            } else {
                None
            }
        })
    }
}

impl Coverage {
    /// Certify whole intervals. Unknown leaves and the unvisited tail stay unresolved.
    pub(super) fn subdivide(
        limit: f64,
        tol: f64,
        budget: usize,
        mut decide: impl FnMut(f64, f64) -> Option<State>,
    ) -> Self {
        let mut out = Self::default();
        let mut ranges = vec![(0., limit)];
        while let Some((lo, hi)) = ranges.pop() {
            if out.queries >= budget {
                out.exhausted = true;
                out.push(lo, limit, State::Unresolved);
                break;
            }
            out.queries += 1;
            let mid = (lo + hi) * 0.5;
            if let Some(state) = decide(mid, (hi - lo) * 0.5) {
                out.push(lo, hi, state)
            } else if hi - lo <= tol || mid <= lo || mid >= hi {
                out.push(lo, hi, State::Unresolved)
            } else {
                ranges.push((mid, hi));
                ranges.push((lo, mid))
            }
        }
        out
    }
}

/// Shared bound over all candidate pairs. A capped search still reports
/// its best witness but cannot claim that the minimum is resolved.
pub const GAP_TOL: f64 = 0.0001;
pub struct Nearest {
    pub q: f64,
    pub gap: f64,
    pub key: (String, String),
    pub calls: usize,
    pub capped: bool,
}
impl Sweep<'_> {
    // A projection along the hinge axis never changes under rotation.
    fn axial_gap(&self) -> f64 {
        if self.joint.kind == Kind::Slide {
            return 0.;
        }
        let u = self.joint.axis;
        let h = self.half.dot(P(u.0.map(f64::abs)));
        let t = self.corners.map(|v| v.dot(u));
        let lo = t.into_iter().fold(f64::INFINITY, f64::min);
        let hi = t.into_iter().fold(f64::NEG_INFINITY, f64::max);
        lo.max(-hi) - h
    }
    pub fn refine(&self, best: &mut Nearest, limit: f64, name: &str, fixture: &str) {
        if self.axial_gap() >= best.gap - GAP_TOL + EPS {
            return;
        }
        let mut pending = vec![(0., limit)];
        while let Some((a, b)) = pending.pop() {
            if best.calls >= 50000 {
                best.capped = true;
                return;
            }
            let mid = (a + b) * 0.5;
            let arc = self.speed * (b - a) * 0.5 + EPS;
            let bound = (best.gap - GAP_TOL + arc).max(0.);
            best.calls += 1;
            if let Some(d) = self.gap(mid, bound) {
                if !d.is_finite() {
                    best.capped = true;
                    return;
                }
                if d < best.gap {
                    best.q = mid;
                    best.gap = d;
                    best.key = (name.into(), fixture.into())
                }
                if d - arc < best.gap - GAP_TOL && mid > a && mid < b {
                    pending.push((mid, b));
                    pending.push((a, mid));
                }
            }
        }
    }
}
