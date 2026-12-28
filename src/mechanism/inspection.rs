//! The same motion drives named CAD obstacles, optional external fixtures and finger tests.
use super::{
    contact::Contact,
    pose::{direction, find, part_frame, Binding},
    probes::BoxPose,
    query::P,
    schema::Checks,
    travel::{Fixed, Joint, Nearest, State, Sweep, GAP_TOL},
    Meshes, BUDGET, INTERVAL,
};
use crate::{
    eval::{Scene, Solid},
    mesh::Mesh,
    Result,
};
use serde_json::{json, Value};
use std::collections::BTreeSet;

const STOP: &str = "@test_stop";
struct Target<'a> {
    name: &'a str,
    fixed: Fixed,
    expected: Option<&'a str>,
}
struct Witness {
    gap: f64,
    part: String,
    fixture: String,
}
fn event(s: &Sweep<'_>, limit: f64, id: &str, t: &Target) -> Option<Value> {
    let out = s.cover(limit, INTERVAL, BUDGET);
    let first = out.spans.iter().find(|v| v.state != State::Clear);
    let wanted = t.expected == Some(id);
    if first.is_none() && !wanted && !out.exhausted {
        return None;
    }
    let blocked = out.spans.iter().find(|v| v.state == State::Blocked);
    let status = if blocked.is_some() {
        "blocked"
    } else if out.exhausted {
        "unresolved"
    } else if let Some(span) = first {
        if wanted && span.hi == limit && span.hi - span.lo <= 2. * INTERVAL && s.contact_at(limit) {
            "endpoint_contact"
        } else {
            "unresolved"
        }
    } else {
        "missing_contact"
    };
    Some(
        json!({"part":id,"fixture":t.name,"status":status,"intended_at_stop":wanted,
        "first_possible":first.map(|s|s.lo),"first_confirmed":blocked.map(|s|s.lo),
        "budget_reached":out.exhausted,"spans":out.spans}),
    )
}

// Extra fixture geometry exists only for the check. Keep it out of the design, mass and exports.
fn box_mesh(b: BoxPose) -> Mesh {
    let vertices = (0..8)
        .map(|n| std::array::from_fn(|i| b.size_mm[i] * if n & (1 << i) == 0 { -0.5 } else { 0.5 }))
        .collect();
    let faces = vec![
        [0, 2, 3],
        [0, 3, 1],
        [4, 5, 7],
        [4, 7, 6],
        [0, 1, 5],
        [0, 5, 4],
        [2, 6, 7],
        [2, 7, 3],
        [0, 4, 6],
        [0, 6, 2],
        [1, 3, 7],
        [1, 7, 5],
    ];
    Mesh { vertices, faces }
}

pub struct Screen<'a> {
    targets: Vec<Target<'a>>,
    external: Option<BoxPose>,
    held: bool,
    pub contact: Option<Contact<'a>>,
    joint: Joint,
    limit: f64,
}
impl<'a> Screen<'a> {
    pub fn new(
        scene: &Scene,
        b: &Binding,
        c: Option<&'a Checks>,
        contact: Option<Contact<'a>>,
        joint: Joint,
        limit: f64,
        end: Option<BoxPose>,
    ) -> Result<Self> {
        let mut targets = vec![];
        let mut held = false;
        if let Some(checks) = c {
            for obs in &checks.obstacles {
                let fixed = obstacle(scene, b, &obs.part)?;
                targets.push(Target {
                    name: &obs.part,
                    fixed,
                    expected: obs.contact_at_end.as_deref(),
                });
            }
            if let Some(stop) = &checks.test_stop {
                let probe = end.ok_or("missing endpoint fixture")?;
                held = stop.held.is_some();
                targets.push(Target {
                    name: STOP,
                    fixed: probe.fixed(),
                    expected: Some(&stop.part),
                });
            }
        }
        for t in &targets {
            if let Some(name) = t.expected {
                if !b.members.contains(name) {
                    return Err(format!("expected moving contact on {name}"));
                }
            }
        }
        Ok(Self {
            targets,
            external: end,
            held,
            contact,
            joint,
            limit,
        })
    }
    pub fn check(
        mut self,
        scene: &Scene,
        moving: &BTreeSet<String>,
        qs: &[f64],
        meshes: &mut Meshes,
        chord: i64,
    ) -> Result<(bool, Value, Value)> {
        let mut events = Vec::new();
        let mut samples: Vec<_> = qs
            .iter()
            .map(|_| Witness {
                gap: f64::INFINITY,
                part: String::new(),
                fixture: String::new(),
            })
            .collect();
        let mut best = Nearest {
            q: 0.,
            gap: f64::INFINITY,
            key: Default::default(),
            calls: 0,
            capped: false,
        };
        let mut named_fault = false;
        let mut pairs = 0;
        for part in scene.parts() {
            let id = &part.path;
            let moves = moving.contains(id);
            if self.contact.is_none()
                && self.external.is_none()
                && (!moves || self.targets.is_empty())
            {
                continue;
            }
            let mesh = meshes.take(id)?;
            let frame = part_frame(part);
            if let Some(grip) = &mut self.contact {
                grip.inspect(id, moves, &mesh, frame)?
            }
            if !moves {
                if let Some(b) = self.external {
                    let s = Sweep::new(&mesh, frame, &b.fixed(), self.joint);
                    if s.gap(0., 1e-7).is_some_and(|v| !v.is_finite() || v <= 1e-7) {
                        events.push(
                            json!({"part":id,"fixture":STOP,"status":"fixed_overlap_or_touch"}),
                        );
                    }
                }
                continue;
            }
            for t in &self.targets {
                pairs += 1;
                let s = Sweep::new(&mesh, frame, &t.fixed, self.joint);
                if let Some(v) = event(&s, self.limit, id, t) {
                    named_fault |= t.name != STOP;
                    events.push(v);
                }
                if t.name == STOP {
                    continue;
                }
                for (&q, slot) in qs.iter().zip(&mut samples) {
                    if let Some(d) = s.gap(q, slot.gap) {
                        if !d.is_finite() {
                            return Err(format!("ambiguous containment on {id}"));
                        }
                        if d < slot.gap {
                            slot.gap = d;
                            slot.part.clone_from(id);
                            t.name.clone_into(&mut slot.fixture);
                            if d < best.gap {
                                best.q = q;
                                best.gap = d;
                                best.key = (id.clone(), t.name.into())
                            }
                        }
                    }
                }
                if !named_fault {
                    s.refine(&mut best, self.limit, id, t.name)
                }
            }
        }
        if let (Some(b), Some(grip)) = (self.external, &mut self.contact) {
            grip.inspect(STOP, false, &box_mesh(b), b.fixed().frame)?;
        }
        let (grip_ok, grip) = self
            .contact
            .map(Contact::finish)
            .unwrap_or((true, Value::Null));
        if self.targets.is_empty() {
            return Ok((grip_ok, grip, Value::Null));
        }
        events.sort_by(|a, b| {
            a["first_possible"]
                .as_f64()
                .unwrap_or(f64::INFINITY)
                .total_cmp(&b["first_possible"].as_f64().unwrap_or(f64::INFINITY))
        });
        let near = !named_fault
            && best.gap.is_finite()
            && (best.capped || best.gap <= GAP_TOL + chord as f64 / 1000.);
        let passed = grip_ok && !near && events.iter().all(|e| e["status"] == "endpoint_contact");
        let closest = (!named_fault && best.gap.is_finite()).then(|| {
            json!({
                "part":best.key.0, "fixture":best.key.1, "gap_mm":best.gap,
                "q":best.q, "review_required":near, "budget_reached":best.capped
            })
        });
        let samples: Vec<_> = samples
            .into_iter()
            .zip(qs)
            .filter(|(w, _)| w.gap.is_finite())
            .map(|(w, q)| json!({"q":q,"gap_mm":w.gap,"part":w.part,"fixture":w.fixture}))
            .collect();
        let mode = self.external.map(|_| {
            if self.held {
                "fixed_world"
            } else {
                "derived_at_limit"
            }
        });
        let names: Vec<_> = self.targets.iter().map(|t| t.name).collect();
        Ok((
            passed,
            grip,
            json!({"targets":names,"pairs":pairs,"events":events,"closest":closest,"samples":samples,
            "external_fixture":self.external,"fixture_mode":mode,"interval":INTERVAL,"scope":"declared boxes only"}),
        ))
    }
}
pub fn stop_at_end(scene: &Scene, checks: Option<&Checks>) -> Result<Option<BoxPose>> {
    let Some(stop) = checks.and_then(|v| v.test_stop.as_ref()) else {
        return Ok(None);
    };
    let f = part_frame(find(scene, &stop.part)?);
    if f.reflected {
        return Err("reflected stop frame".into());
    }
    let axis = direction(f, &stop.axis)?;
    let mut b = BoxPose::against(f, P(f.point(stop.point_mm)), axis, stop.size_mm);
    b.validate()?;
    if let Some(held) = stop.held {
        if held.size_mm != b.size_mm {
            return Err("held fixture size differs".into());
        }
        b = held;
    }
    Ok(Some(b))
}
fn obstacle(scene: &Scene, b: &Binding, name: &str) -> Result<Fixed> {
    if b.members.contains(name) {
        return Err(format!("moving fixture {name}"));
    }
    let p = find(scene, name)?;
    let frame = part_frame(p);
    if frame.reflected {
        return Err("reflected fixture".into());
    }
    match &*p.solid {
        Solid::Plate {
            width,
            depth,
            height,
            holes,
            bevel,
        } if holes.is_empty() && *bevel == 0. => Ok(Fixed {
            center: P(frame.point([0., 0., height * 0.5])),
            frame,
            half: P([width * 0.5, depth * 0.5, height * 0.5]),
        }),
        _ => Err(format!(
            "unsupported fixture {name}: expected an uncut, square-edged box"
        )),
    }
}
