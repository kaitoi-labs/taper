//! Continuous checks on declared collision shapes, in the nearest common ancestor's frame.
//! Coordinates vary linearly between two named poses. This does not predict dynamics.
mod cylinder;
mod minimum;
mod touch;

use super::{
    assembly::Tree,
    physical::{Collider, Proxy},
    plan::Kind,
    pose::Axis,
    query::{EPS, P},
    travel::{Coverage, State},
    Plan,
};
use crate::{frame::Frame, Result};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct Paths {
    pub segments: Vec<Segment>,
    pub allowed: BTreeSet<[String; 2]>,
}

pub(super) struct Segment {
    pub poses: [String; 2],
    pub limit: Option<Limit>,
    pub touch: Vec<[String; 2]>,
}

impl Segment {
    pub fn between(&self) -> Option<&[String; 2]> {
        self.limit.as_ref().and_then(|l| l.between.as_ref())
    }
}

pub(super) struct Limit {
    pub mm: f64,
    pub between: Option<[String; 2]>,
}

// Bound the work of the entire inspection, including pathological grazing contacts.
const MAX_PAIRS: usize = 4096;
const MAX_QUERIES: usize = 262144;
const PER_PAIR: usize = 8192;
const TOL: f64 = 1e-6;

struct Motion<'a> {
    plans: &'a [&'a Plan],
    axes: &'a [Axis],
    from: &'a [f64],
    to: &'a [f64],
}

struct Distance {
    lower: f64, // Projected separation (zero when no separating plane was found).
    upper: f64, // Point-pair distance, or negative for certified overlap.
    axis: P,
}

struct Placed {
    shape: Collider,
    center: P,
    axes: [P; 3],
    half: P,
    drift: P,
    radius: f64,
}

impl Motion<'_> {
    fn sweep(&self, pair: &Pair<'_>, budget: usize) -> Coverage {
        let Pair { a, b, .. } = pair;
        Coverage::subdivide(1., TOL, budget, |t, dt| {
            classify(self.place(a.0, a.1, t, dt), self.place(b.0, b.1, t, dt))
        })
    }

    fn place(&self, proxy: &Proxy<'_>, path: &[usize], t: f64, dt: f64) -> Placed {
        let b = proxy.pose;
        let mut f = Frame {
            origin: b.center_mm,
            axes: b.axes,
            reflected: false,
        };
        let half = P(b.size_mm) * 0.5;
        let mut radius = 0.;
        let mut drift = P([0.; 3]);
        for &i in path {
            let axis = &self.axes[i];
            let delta = self.to[i] - self.from[i];
            let kind = self.plans[i].kind;
            let q = self.from[i] + t * delta;
            match kind {
                Kind::Slide => drift = drift + P(axis.u) * (dt * delta),
                Kind::Hinge => {
                    // A parent transform preserves distances. Add the arc bound of
                    // the midpoint box to the motion already bounded below it.
                    // Pure spin of a circular section moves only its centre. Retain
                    // the full bound on articulated or obliquely mounted cylinders.
                    let spin = proxy.shape == Collider::Cylinder
                        && path.len() == 1
                        && P(axis.u).cross(P(f.axes[2])).len() <= 8. * f64::EPSILON;
                    let r = P(axis.u).cross(P(f.origin) - P(axis.o)).len()
                        + if spin { 0. } else { half.len() };
                    radius += drift.len() + delta.abs().to_radians() * dt * r;
                    drift = P([0.; 3]);
                }
            }
            f = axis.transform(kind, q, f);
        }
        Placed {
            shape: proxy.shape,
            center: P(f.origin),
            axes: f.axes.map(P),
            half,
            drift,
            radius,
        }
    }
}

impl Placed {
    fn support(&self, u: P) -> f64 {
        if self.shape == Collider::Cylinder {
            let [x, y, z] = self.axes.map(|a| a.dot(u));
            self.half.0[0] * (x * x + y * y).sqrt() + self.half.0[2] * z.abs()
        } else {
            self.half.dot(P(self.axes.map(|a| a.dot(u).abs())))
        }
    }
}

fn axes(a: &Placed, b: &Placed) -> impl Iterator<Item = P> {
    let (x, y) = (a.axes, b.axes);
    x.into_iter()
        .chain(y)
        .chain(x.into_iter().flat_map(move |v| y.map(|w| v.cross(w))))
}

fn guard(a: &Placed, b: &Placed) -> f64 {
    EPS + 64. * f64::EPSILON * (a.center.len() + b.center.len() + a.half.len() + b.half.len())
}

// For boxes, the 6 face normals and 9 edge cross products include every facet
// normal of the Minkowski difference. One persistent separation proves clearance.
// If all facets enclose a ball larger than the possible motion, overlap persists.
fn classify(a: Placed, b: Placed) -> Option<State> {
    let offset = a.center - b.center;
    let drift = a.drift - b.drift;
    let guard = guard(&a, &b);
    if a.shape == Collider::Cylinder || b.shape == Collider::Cylinder {
        let d = cylinder::distance(&a, &b);
        let turn = a.radius + b.radius;
        if d.lower > guard + turn + drift.dot(d.axis).abs() {
            return Some(State::Clear);
        }
        let motion = turn + drift.len();
        if d.upper + motion < -guard {
            return Some(State::Blocked);
        }
        return (motion <= guard).then_some(State::Unresolved);
    }
    let mut uncertain = false;
    let mut grazing = false;
    for axis in axes(&a, &b) {
        let len = axis.len();
        if len == 0. {
            continue;
        }
        let u = axis * (1. / len);
        let margin = offset.dot(u).abs() - a.support(u) - b.support(u);
        let displacement = a.radius + b.radius + drift.dot(u).abs();
        if !margin.is_finite() || !displacement.is_finite() {
            return Some(State::Unresolved);
        }
        if margin > displacement + guard {
            return Some(State::Clear);
        }
        if margin.abs() + displacement <= guard {
            grazing = true;
        } else if margin >= -displacement - guard {
            uncertain = true;
        }
    }
    // A slide can maintain tangency for an entire interval. Once every other
    // projection overlaps, further subdivision cannot prove strict separation.
    if uncertain {
        None
    } else if grazing {
        Some(State::Unresolved)
    } else {
        Some(State::Blocked)
    }
}

fn chain(tree: &Tree, mut id: usize) -> Vec<usize> {
    let mut path = Vec::new();
    while id < tree.parent.len() {
        path.push(id);
        id = tree.parent[id];
    }
    path
}

struct Pair<'a> {
    parts: [&'a str; 2],
    a: (&'a Proxy<'a>, &'a [usize]),
    b: (&'a Proxy<'a>, &'a [usize]),
}

fn pairs<'a>(
    paths: &Paths,
    chains: &'a [Vec<usize>],
    colliders: &'a [Vec<Proxy<'a>>],
) -> Result<Vec<Pair<'a>>> {
    let mut allowed: BTreeSet<_> = paths
        .allowed
        .iter()
        .map(|[a, b]| [a.as_str(), b.as_str()])
        .collect();
    let mut pairs = Vec::new();
    let mut count = 0;
    for (i, body) in colliders.iter().enumerate() {
        for (j, other) in colliders[..i].iter().enumerate() {
            // Cancel shared motion, including siblings under a rotating parent.
            let (left, right) = (&chains[i], &chains[j]);
            let shared = left
                .iter()
                .rev()
                .zip(right.iter().rev())
                .take_while(|(a, b)| a == b)
                .count();
            for a in body {
                for b in other {
                    count += paths.segments.len();
                    if count > MAX_PAIRS {
                        return Err("too many collider pairs across sweeps".into());
                    }
                    let mut parts = [a.part, b.part];
                    parts.sort();
                    if !allowed.remove(&parts) {
                        pairs.push(Pair {
                            parts,
                            a: (a, &left[..left.len() - shared]),
                            b: (b, &right[..right.len() - shared]),
                        });
                    }
                }
            }
        }
    }
    if let Some([a, b]) = allowed.first() {
        return Err(format!(
            "allow_contact needs declared colliders on different bodies: {a} {b}"
        ));
    }
    if pairs.is_empty() {
        return Err("at least one collider pair must be checked".into());
    }
    Ok(pairs)
}

pub(super) fn inspect(
    paths: &Paths,
    tree: &Tree,
    plans: &[&Plan],
    axes: &[Axis],
    named: &BTreeMap<String, Vec<f64>>,
    colliders: &[Vec<Proxy<'_>>],
) -> Result<(bool, Value)> {
    let chains: Vec<_> = (0..colliders.len()).map(|i| chain(tree, i)).collect();
    let pairs = pairs(paths, &chains, colliders)?;
    // Mass accounting and collision coverage are independent.
    let covered: BTreeSet<_> = colliders.iter().flatten().map(|b| b.part).collect();
    let unboxed: Vec<_> = tree
        .owner
        .keys()
        .filter(|name| !covered.contains(name.as_str()))
        .collect();
    let mut remaining = MAX_QUERIES;
    let mut segments = Vec::new();
    let mut passed = true;
    for segment in &paths.segments {
        let [from, to] = &segment.poses;
        let pose = |k: &str| {
            named
                .get(k)
                .ok_or_else(|| format!("unknown sweep pose {k}"))
        };
        let motion = Motion {
            plans,
            axes,
            from: pose(from)?,
            to: pose(to)?,
        };
        if motion.from == motion.to {
            return Err("sweep needs two different configurations".into());
        }
        let start = remaining;
        let mut issues = Vec::new();
        let mut state = State::Clear;
        let between = segment.between();
        if let Some(names) = between {
            if !pairs.iter().any(|p| &p.parts == names) {
                return Err(format!(
                    "clearance needs a non-exempt collider pair on different bodies: {} {}",
                    names[0], names[1]
                ));
            }
        }
        let mut minimum = segment.limit.as_ref().map(minimum::Search::new);
        let mut contacts = Vec::new();
        for pair in &pairs {
            let parts = &pair.parts;
            let budget = PER_PAIR.min(remaining);
            let check = minimum
                .as_mut()
                .filter(|_| between.is_none_or(|names| parts == names));
            let coverage = if let Some(search) = check {
                search.cover(&motion, pair, budget)
            } else if segment.touch.iter().any(|names| names == parts) {
                let (coverage, contact) = touch::check(&motion, pair, budget);
                match contact.state() {
                    State::Blocked => state = State::Blocked,
                    State::Unresolved if state == State::Clear => state = State::Unresolved,
                    _ => {}
                }
                contacts.push(contact);
                coverage
            } else {
                motion.sweep(pair, budget)
            };
            remaining -= coverage.queries;
            if coverage.spans.iter().all(|s| s.state == State::Clear) {
                continue;
            }
            if coverage.spans.iter().any(|s| s.state == State::Blocked) {
                state = State::Blocked;
            } else if state == State::Clear {
                state = State::Unresolved;
            }
            issues.push(json!({
                "parts":parts,"spans":coverage.spans,"exhausted":coverage.exhausted
            }));
        }
        // A sampled shortfall is conclusive even if a whole interval
        // around it could not be classified before the work limit.
        if minimum
            .as_ref()
            .is_some_and(|m| m.state() == State::Blocked)
        {
            state = State::Blocked;
        }
        passed &= state == State::Clear;
        let mut record = json!({"from":from,"to":to,"state":state,"pairs":pairs.len(),
            "queries":start-remaining,"issues":issues});
        if contacts.len() != segment.touch.len() {
            return Err("touch needs non-exempt colliders on different bodies".into());
        }
        if !contacts.is_empty() {
            record["contacts"] = json!(contacts);
        }
        if let Some(search) = minimum {
            record["minimum"] = search.report();
        }
        segments.push(record);
    }
    Ok((
        passed,
        json!({"interpolation":"linear in joint coordinates","domain":[0,1],
        "unboxed_parts":unboxed,"allowed_contacts":paths.allowed,"segments":segments}),
    ))
}
