//! An opt-in mechanism reader. Both input formats share one evaluator with no file access.
//! One fixed base with rigid links. Distances are mm, angles are degrees.
mod assembly;
mod clearance;
mod command;
pub use command::Request;
mod contact;
mod footprint;
mod inspection;
mod meshes;
mod mjcf;
mod moments;
mod overrides;
mod physical;
mod plan;
mod pose;
mod probes;
mod query;
mod schema;
mod script;
mod sequence;
mod travel;
#[cfg(target_arch = "wasm32")]
mod wasm;

use crate::{
    language::{edited, Overrides},
    revision::Document,
    Result,
};
use contact::Contact;
use inspection::{stop_at_end, Screen};
use meshes::Meshes;
use plan::{Kind, Plan};
use pose::{direction, Binding};
use query::P;
use schema::Spec;
use script::Script;
use serde_json::{json, Value};
use std::collections::BTreeMap;

const GRAVITY: [f64; 3] = [0., 0., -9.80665];
const INTERVAL: f64 = 0.0001;
const BUDGET: usize = 8192;

/// Resolved diagnostic data is returned even if a physical check requires review.
/// A malformed or mismatched document returns an error without a partial result.
pub struct Inspection {
    report: Value,
    resolved: Option<Verified>,
}

enum Verified {
    Single(Box<Resolved>),
    Assembly(Box<assembly::Resolved>),
}

// Keep one verified scene for export. Poses share its editable source and follow the stop.
struct Resolved {
    spec: Spec,
    binding: Binding,
    bodies: Option<(physical::BodyData, physical::BodyData)>,
    authored: crate::revision::Proposal,
    pads: Option<[probes::BoxPose; 2]>,
    start: f64,
    limit: f64,
}

impl Inspection {
    /// True when the declared checks passed. Omitted obstacles are outside the scope.
    pub fn passed(&self) -> bool {
        self.resolved.is_some()
    }

    pub fn report(&self) -> &Value {
        &self.report
    }

    fn checked(&self) -> Result<&Verified> {
        self.resolved
            .as_ref()
            .ok_or_else(|| "resolve the mechanism review before export".into())
    }

    /// Produce a new script for a verified named pose, leaving the source untouched.
    pub fn pose(&self, name: &str) -> Result<String> {
        let d = match self.checked()? {
            Verified::Single(d) => d,
            Verified::Assembly(d) => return d.pose(name),
        };
        let p = &d.spec.joint;
        let pose = p
            .poses
            .iter()
            .find(|v| v.name == name)
            .ok_or_else(|| format!("unknown pose {name}"))?;
        edited(
            d.authored.source(),
            &set(p, sample_position(d.limit, pose.fraction)),
        )
    }

    /// Export in SI units, with explicit inertias and embedded visual meshes.
    pub fn mjcf(&self) -> Result<String> {
        match self.checked()? {
            Verified::Single(d) => mjcf::write(d),
            Verified::Assembly(d) => mjcf::assembly(d),
        }
    }
}
fn set(p: &Plan, q: f64) -> Overrides {
    [(p.driver.clone(), format!("{q}{}", p.unit()))].into()
}
fn sample_position(limit: f64, f: f64) -> f64 {
    if f == 1. {
        limit
    } else {
        ((limit * f * 1000.).round() / 1000.).min(limit)
    }
}
/// Inspect a script and a version 1 mechanism description. Chord tolerance is in micrometres.
pub fn inspect(source: &str, description: &str, chord_um: i64) -> Result<Inspection> {
    inspect_script(source, Some(description), chord_um)?.ok_or_else(|| "missing mechanism".into())
}

/// Inspect a native block or a companion description. With neither, check the design and return None.
pub fn inspect_script(
    source: &str,
    companion: Option<&str>,
    chord_um: i64,
) -> Result<Option<Inspection>> {
    if !(1..=100).contains(&chord_um) {
        return Err("chord must be 1..100 micrometres".into());
    }
    let (spec, paths) = match (script::read(source)?, companion) {
        (Some(_), Some(_)) => {
            return Err("use either an inline mechanism or a companion file".into())
        }
        (Some(block), None)
            if !block.other.is_empty() || !block.loose.is_empty() || !block.motors.is_empty() =>
        {
            return assembly::evaluate(source, block, chord_um).map(Some)
        }
        (Some(block), None) => (block.first, block.paths),
        (None, Some(json)) => (Spec::parse(json)?, clearance::Paths::default()),
        (None, None) => {
            Document::open(source)?;
            return Ok(None);
        }
    };
    evaluate(source, spec, paths, chord_um).map(Some)
}

// The joint and contact checks consume a typed design, independent of its input format.
fn evaluate(
    source: &str,
    spec: Spec,
    paths: clearance::Paths,
    chord_um: i64,
) -> Result<Inspection> {
    let p = &spec.joint;
    let (start, limit) = p.limits(source)?;
    let doc = Document::open(&edited(source, &set(p, 0.))?)?;
    let scene = doc.current().scene();
    if scene.name() != spec.design {
        return Err(format!(
            "mechanism belongs to {}, got {}",
            spec.design,
            scene.name()
        ));
    }
    let b = Binding::bind(scene, p)?;
    let (site, _, _) = b.check(scene, p, 0.)?;
    let axis = travel::Joint {
        origin: P(b.axis.o),
        axis: P(b.axis.u),
        kind: p.kind,
    };
    let mut meshes = Meshes::new(scene, chord_um)?;
    let bodies = spec
        .physics
        .as_ref()
        .map(|d| d.bind(scene, p, &b, &mut meshes))
        .transpose()?;
    let contact = spec
        .grasp
        .as_ref()
        .map(|g| Contact::bind(p, g, site, &mut meshes, axis, limit))
        .transpose()?;
    let mut end = None;
    let mut states = BTreeMap::new();
    let mut authored = None;
    let mut pads = None;
    let qs: Vec<_> = (0..=24)
        .map(|i| sample_position(limit, i as f64 / 24.))
        .collect();
    let mut named = serde_json::Map::new();
    for name in &p.poses {
        let q = sample_position(limit, name.fraction);
        named.insert(name.name.clone(), json!(q));
    }
    // Never derive moving masses, interaction positions and checks from separate script revisions.
    for q in qs
        .iter()
        .copied()
        .chain([start])
        .chain(p.poses.iter().map(|n| sample_position(limit, n.fraction)))
    {
        if states.contains_key(&q.to_bits()) {
            continue;
        }
        let r = doc.propose(set(p, q))?;
        let c = &r.changes;
        if !c.added.is_empty()
            || !c.removed.is_empty()
            || !c.reparented.is_empty()
            || !c.reshaped.is_empty()
            || !c.recolored.is_empty()
            || c.groups.iter().any(|g| *g != p.group)
        {
            return Err(format!("non-rigid change at {q}"));
        }
        if p.limits(r.source())? != (q, limit) {
            return Err(format!("dependent stop or driver at {q}"));
        }
        let (f, drift, radial) = b.check(r.scene(), p, q)?;
        if q == limit {
            end = stop_at_end(r.scene(), spec.checks.as_ref())?
        }
        let mut v = json!({"q":q,"axes":f.axes,"site_mm":f.origin,"normal":direction(f,&p.site.normal_axis)?,
            "max_position_error_mm":drift,"bearing_error_mm":radial});
        if let Some((_, moving)) = &bodies {
            let state = moving.sample(r.scene())?;
            let gravity = moments::scale(GRAVITY, state.mass_kg);
            let arm = moments::scale(moments::sub(state.center_mm, b.axis.o), 1e-3);
            v["load"] = match p.kind {
                Kind::Hinge => json!({"axis_inertia_kg_m2":state.about(b.axis.o,b.axis.u),
                    "gravity_torque_Nm":moments::dot(b.axis.u,moments::cross(arm,gravity))}),
                Kind::Slide => json!({"gravity_force_N":moments::dot(b.axis.u,gravity)}),
            };
            v["moving"] = json!(state);
            physical::record(&mut v, &moving.proxies(r.scene())?);
        }
        if let Some(g) = &contact {
            v["pads"] = json!(g.at(f));
        }
        if q == start {
            pads = contact.as_ref().map(|g| g.at(f));
            authored = Some(r);
        }
        states.insert(q.to_bits(), v);
    }
    let samples: Vec<_> = qs.iter().map(|q| &states[&q.to_bits()]).collect();
    let screen = Screen::new(scene, &b, spec.checks.as_ref(), contact, axis, limit, end)?;
    let (mut passed, grasp, travel) =
        screen.check(scene, &b.members, &qs, &mut meshes, chord_um)?;
    let mut report = json!({"version":1,"design":scene.name(),"binding":p,"joint":p.name,
        "group":p.group,"driver":p.driver,"stop":p.stop,
        "default":states[&start.to_bits()],"max":limit,"unit":p.unit(),"poses":named,
        "axis":b.axis.u,"pivot_mm":b.axis.o,"site":p.site.name,"target":p.site.part,"parts":scene.parts().len(),
        "members":b.members,"frame":"world Z up, distances in mm","samples":samples,
        "chord_um":chord_um,"evaluated_poses":states.len(),"meshed_parts":meshes.count,"grasp":grasp,"travel":travel,
        "passed":passed,"scope":"declared checks only","physics":null});
    // Custom poses can fall between the 25 inspection stations.
    // Store only the additional states, with their resolved joint positions.
    let additional = states
        .iter()
        .filter_map(|(&bits, state)| {
            let q = f64::from_bits(bits);
            (q != start && !qs.contains(&q)).then_some(state)
        })
        .collect::<Vec<_>>();
    if !additional.is_empty() {
        report["additional_states"] = json!(additional);
    }
    if let (Some((base, moving)), Some(input)) = (&bodies, &spec.physics) {
        if !paths.segments.is_empty() {
            let tree = assembly::Tree::bind(scene, &[p])?;
            let named = p
                .poses
                .iter()
                .map(|pose| {
                    (
                        pose.name.clone(),
                        vec![sample_position(limit, pose.fraction)],
                    )
                })
                .collect();
            let colliders = [moving.proxies(scene)?, base.proxies(scene)?];
            let (clear, result) = clearance::inspect(
                &paths,
                &tree,
                &[p],
                std::slice::from_ref(&b.axis),
                &named,
                &colliders,
            )?;
            passed &= clear;
            report["clearance"] = result;
            report["passed"] = json!(passed);
        }
        let basis = if input.base.overrides.is_empty() && input.moving.overrides.is_empty() {
            concat!(
                "calculated from declared contributors and mesh volumes; ",
                "inertia about each center of mass; verify disjoint regions separately"
            )
        } else {
            "mass from declared contributors, local overrides in input, world tensors about each center of mass"
        };
        report["physics"] = json!({
            "input":input, "gravity_m_s2":GRAVITY,
            "basis": basis,
            "fixed": {
                "name": base.label, "solids": base.contributions, "excluded": base.omitted,
                "rest": base.sample(scene)?
            },
            "moving": {
                "name": moving.label, "solids": moving.contributions, "excluded": moving.omitted,
                "rest": moving.sample(scene)?
            }
        });
        physical::record(&mut report["physics"]["fixed"], &base.proxies(scene)?);
    }
    let resolved = if passed {
        Some(Verified::Single(Box::new(Resolved {
            spec,
            binding: b,
            bodies,
            authored: authored.ok_or("missing authored configuration")?,
            pads,
            start,
            limit,
        })))
    } else {
        None
    };
    Ok(Inspection { report, resolved })
}
