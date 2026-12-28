//! First contact at the end of a linear approach. A contact requirement never
//! excludes a pair from collision checks on this or any other sweep.
use super::{axes, guard, minimum, Coverage, Motion, Pair, Placed, State, EPS};
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    Reached,
    Missed,
    Interference,
    Unresolved,
}

#[derive(Serialize)]
pub(super) struct Contact<'a> {
    parts: [&'a str; 2],
    outcome: Outcome,
    end_gap_bounds_mm: Option<[f64; 2]>,
}

impl Contact<'_> {
    pub(super) fn state(&self) -> State {
        match self.outcome {
            Outcome::Reached => State::Clear,
            Outcome::Missed | Outcome::Interference => State::Blocked,
            Outcome::Unresolved => State::Unresolved,
        }
    }
}

// With translation only, separation along a fixed direction is affine. A
// shared supporting plane at closure and strict separation at the start
// certify the entire approach. A through-crossing fails the start test.
// Candidate axes are only witnesses. Failure to find one proves nothing.
fn approaching(a: &Placed, b: &Placed, rounding: f64) -> bool {
    if a.radius != 0. || b.radius != 0. {
        return false;
    }
    let end = a.center - b.center;
    let start = end - (a.drift - b.drift);
    let candidates = axes(a, b).chain([end, end - a.axes[2] * end.dot(a.axes[2])]);
    for axis in candidates {
        let len = axis.len();
        if len <= EPS {
            continue;
        }
        let u = axis * (end.dot(axis).signum() / len);
        let support = a.support(u) + b.support(u);
        if end.dot(u) >= support - rounding && start.dot(u) > support + guard(a, b) {
            return true;
        }
    }
    false
}

pub(super) fn check<'a>(
    motion: &Motion<'_>,
    pair: &Pair<'a>,
    budget: usize,
) -> (Coverage, Contact<'a>) {
    let mut contact = Contact {
        parts: pair.parts,
        outcome: Outcome::Unresolved,
        end_gap_bounds_mm: None,
    };
    if budget == 0 {
        return (motion.sweep(pair, 0), contact);
    }
    let a = motion.place(pair.a.0, pair.a.1, 1., 1.);
    let b = motion.place(pair.b.0, pair.b.1, 1., 1.);
    let d = minimum::closest(&a, &b);
    let eps = guard(&a, &b);
    contact.end_gap_bounds_mm = Some([(d.lower - eps).max(0.), d.upper.max(0.) + eps]);
    // Only absorb arithmetic roundoff. The search guard isn't a fit tolerance.
    let rounding = (eps - EPS).min(EPS);
    if d.upper.abs() <= rounding && approaching(&a, &b, rounding) {
        contact.outcome = Outcome::Reached;
        return (
            Coverage {
                queries: 1,
                ..Coverage::default()
            },
            contact,
        );
    }
    let mut coverage = motion.sweep(pair, budget - 1);
    coverage.queries += 1;
    if d.upper < -eps || coverage.spans.iter().any(|s| s.state == State::Blocked) {
        contact.outcome = Outcome::Interference;
    } else if d.lower > eps {
        contact.outcome = Outcome::Missed;
    }
    (coverage, contact)
}
