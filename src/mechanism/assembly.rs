//! Fixed-base joint trees. Part ownership comes from the design, never a second hierarchy.
//! Indices 0..n follow declaration order. Slot n is the stationary base, followed by loose bodies.
use super::{
    physical::BodyData,
    pose::{check_frame, direction, part_frame, Axis},
    sample_position, Inspection, Meshes, Plan, Script, Verified, GRAVITY,
};
use crate::{
    eval::Scene,
    language::{edited, Overrides},
    report,
    revision::{Document, Proposal},
    Result,
};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Tree {
    pub parent: Vec<usize>,
    pub owner: BTreeMap<String, usize>,
}

impl Tree {
    pub(super) fn bind(scene: &Scene, plans: &[&Plan]) -> Result<Self> {
        let groups = scene.groups();
        let base = plans.len();
        let mut joints = BTreeMap::new();
        let mut ids = Vec::new();
        let mut drivers = BTreeSet::new();
        let mut sites = BTreeSet::new();
        for (i, p) in plans.iter().enumerate() {
            let id = groups
                .iter()
                .position(|g| g.name == p.group)
                .ok_or_else(|| format!("unresolved group {}", p.group))?;
            if joints.insert(id, i).is_some()
                || !drivers.insert(&p.driver)
                || !sites.insert(&p.site.name)
            {
                return Err("each joint needs its own group, driver and site name".into());
            }
            ids.push(id);
        }
        // The group tree is already acyclic. Skip frames with no joint of their own.
        let nearest = |mut group: Option<usize>| {
            while let Some(id) = group {
                if let Some(&i) = joints.get(&id) {
                    return i;
                }
                group = groups[id].parent;
            }
            base
        };
        let parent: Vec<_> = ids.iter().map(|&id| nearest(groups[id].parent)).collect();
        let owner: BTreeMap<_, _> = scene
            .parts()
            .iter()
            .map(|part| (part.path.clone(), nearest(part.parent)))
            .collect();
        for (i, p) in plans.iter().enumerate() {
            if drivers.contains(&p.stop) {
                return Err(format!("{} cannot drive a stop", p.stop));
            }
            if owner.get(&p.fixed.part) != Some(&parent[i]) {
                return Err(format!("{} axis must belong to its parent body", p.group));
            }
            for part in std::iter::once(&p.site.part).chain(p.bearings.iter().map(|a| &a.part)) {
                if owner.get(part) != Some(&i) {
                    return Err(format!("{part} must belong directly to {}", p.group));
                }
            }
        }
        Ok(Self { parent, owner })
    }

    // Mass contributors own both the visible geometry and the collision proxies.
    // A loose part cannot anchor a joint or ride on another link.
    fn assign_loose(&mut self, script: &Script) -> Result<()> {
        let base = self.parent.len();
        for (i, body) in script.loose.iter().enumerate() {
            for part in body.contributions.iter().flat_map(|c| &c.parts) {
                let slot = self
                    .owner
                    .get_mut(part)
                    .ok_or_else(|| format!("unknown loose part {part}"))?;
                if *slot != base || script.links().any(|(p, _)| &p.fixed.part == part) {
                    return Err(format!(
                        "loose part {part} is already assigned or anchors a joint"
                    ));
                }
                *slot = base + 1 + i;
            }
        }
        Ok(())
    }

    fn members(&self, i: usize) -> BTreeSet<String> {
        self.owner
            .iter()
            .filter(|(_, v)| **v == i)
            .map(|(k, _)| k.clone())
            .collect()
    }

    fn bodies(&self, script: &Script, meshes: &mut Meshes) -> Result<Vec<BodyData>> {
        let Some(first) = &script.first.physics else {
            return Ok(vec![]);
        };
        let all = first.complete()?;
        let mut names = BTreeSet::from([&first.base.name]);
        let mut bodies = Vec::new();
        for (i, (plan, physics)) in script.links().enumerate() {
            let (body, damping) = physics.ok_or("missing link physics")?;
            if !names.insert(&body.name) {
                return Err(format!("duplicate body {}", body.name));
            }
            damping.check_damping(plan.kind)?;
            bodies.push(body.bind(self.members(i), meshes, all)?);
        }
        bodies.push(
            first
                .base
                .bind(self.members(self.parent.len()), meshes, all)?,
        );
        for body in &script.loose {
            if !names.insert(&body.name) {
                return Err(format!("duplicate body {}", body.name));
            }
            bodies.push(body.bind(self.members(bodies.len()), meshes, true)?);
        }
        Ok(bodies)
    }

    fn check(
        &self,
        rest: &Scene,
        sample: &Scene,
        plans: &[&Plan],
        axes: &[Axis],
        q: &[f64],
    ) -> Result<f64> {
        let mut max = 0f64;
        for (a, b) in rest.parts().iter().zip(sample.parts()) {
            if a.path != b.path {
                return Err("part order changed during motion".into());
            }
            let mut expected = part_frame(a);
            let mut i = self.owner[&a.path];
            // In rest-world coordinates, apply the innermost motion first.
            while i < plans.len() {
                expected = axes[i].transform(plans[i].kind, q[i], expected);
                i = self.parent[i];
            }
            max = max.max(check_frame(b, expected).map_err(|e| format!("{e} at {q:?}"))?);
        }
        Ok(max)
    }
}

pub(super) struct Resolved {
    pub script: Script,
    pub tree: Tree,
    pub authored: Proposal,
    pub bodies: Vec<BodyData>,
    pub start: Vec<f64>,
    pub limit: Vec<f64>,
    pub named: BTreeMap<String, Vec<f64>>,
}

impl Resolved {
    pub fn pose(&self, name: &str) -> Result<String> {
        let q = self
            .named
            .get(name)
            .ok_or_else(|| format!("unknown pose {name}"))?;
        edited(self.authored.source(), &settings(&self.script, q))
    }
}

fn settings(script: &Script, q: &[f64]) -> Overrides {
    script
        .links()
        .zip(q)
        .map(|((p, _), v)| (p.driver.clone(), format!("{v}{}", p.unit())))
        .collect()
}

fn named_poses(plans: &[&Plan], limit: &[f64]) -> Result<BTreeMap<String, Vec<f64>>> {
    let mut result = BTreeMap::<String, Vec<f64>>::new();
    for (i, p) in plans.iter().enumerate() {
        for pose in &p.poses {
            let entry = result.entry(pose.name.clone()).or_default();
            if entry.len() != i {
                return Err(format!("use pose {} on every joint", pose.name));
            }
            entry.push(sample_position(limit[i], pose.fraction));
        }
        if p.poses.len() != result.len() {
            return Err(format!("missing a named pose on {}", p.group));
        }
    }
    Ok(result)
}

// Linear in the number of links. This probes rigging, not continuous clearance.
fn stations(limit: &[f64]) -> impl Iterator<Item = Vec<f64>> + '_ {
    (0..=24).flat_map(move |k| {
        let all: Vec<_> = limit
            .iter()
            .map(|&max| sample_position(max, k as f64 / 24.))
            .collect();
        (0..=limit.len()).map(move |i| {
            if i == limit.len() {
                return all.clone();
            }
            let mut q = vec![0.; limit.len()];
            q[i] = all[i];
            q
        })
    })
}

pub(super) fn evaluate(source: &str, mut script: Script, chord_um: i64) -> Result<Inspection> {
    let plans: Vec<_> = script.links().map(|(p, _)| p).collect();
    let params = report::params(source)?;
    let (start, limit): (Vec<_>, Vec<_>) = plans
        .iter()
        .map(|p| p.resolve(&params))
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .unzip();
    let named = named_poses(&plans, &limit)?;
    let doc = Document::open(&edited(source, &settings(&script, &vec![0.; plans.len()]))?)?;
    let rest = doc.current().scene();
    let mut tree = Tree::bind(rest, &plans)?;
    tree.assign_loose(&script)?;
    let axes = plans
        .iter()
        .map(|p| Axis::from(rest, &p.fixed))
        .collect::<Result<Vec<_>>>()?;
    let mut meshes = Meshes::new(rest, chord_um)?;
    let bodies = tree.bodies(&script, &mut meshes)?;
    let mut authored = None;
    let mut states = Vec::new();
    let mut seen = BTreeSet::new();
    for q in std::iter::once(start.clone())
        .chain(named.values().cloned())
        .chain(stations(&limit))
    {
        if !seen.insert(q.iter().map(|v| v.to_bits()).collect::<Vec<_>>()) {
            continue;
        }
        let r = doc.propose(settings(&script, &q))?;
        let c = &r.changes;
        if !c.added.is_empty()
            || !c.removed.is_empty()
            || !c.reparented.is_empty()
            || !c.reshaped.is_empty()
            || !c.recolored.is_empty()
            || c.groups
                .iter()
                .any(|g| !plans.iter().any(|p| p.group == *g))
        {
            return Err(format!("non-rigid change at {q:?}"));
        }
        let scene = r.scene();
        let err = tree.check(rest, scene, &plans, &axes, &q)?;
        let params = report::params(r.source())?;
        let mut sites = Vec::new();
        for (i, p) in plans.iter().enumerate() {
            if p.resolve(&params)? != (q[i], limit[i]) {
                return Err(format!("dependent stop or driver on {}", p.group));
            }
            let axis = Axis::from(scene, &p.fixed)?;
            let (site, radial) = axis.site(scene, p)?;
            sites.push(json!({
                "site_mm": site.origin,
                "normal": direction(site, &p.site.normal_axis)?,
                "axis": axis.u,
                "pivot_mm": axis.o,
                "bearing_error_mm": radial
            }));
        }
        states.push(json!({"q": q, "sites": sites, "max_position_error_mm": err}));
        if q == start {
            authored = Some(r)
        }
    }
    let mut joints = Vec::new();
    for (i, p) in plans.iter().enumerate() {
        joints.push(json!({
            "binding": p,
            "parent": plans.get(tree.parent[i]).map(|v| &v.group),
            "members": tree.members(i),
            "max": limit[i],
            "unit": p.unit()
        }));
    }
    let mut report = json!({
        "version": 2, "design": rest.name(), "mechanism": script.name, "passed": true,
        "scope": "sampled rigid motion and declared properties only",
        "frame": "world Z up, distances in mm",
        "parts": rest.parts().len(), "joints": joints, "default": start,
        "poses": named, "evaluated_poses": states.len(), "samples": states,
        "chord_um": chord_um, "meshed_parts": meshes.count, "physics": null
    });
    if let Some(f) = &script.first.physics {
        let colliders = bodies
            .iter()
            .map(|body| body.proxies(rest))
            .collect::<Result<Vec<_>>>()?;
        let mut records = Vec::new();
        for (i, body) in bodies.iter().enumerate() {
            let mut entry = json!({
                "name": body.label, "group": plans.get(i).map(|p| &p.group),
                "rest": body.sample(rest)?,
                "solids": body.contributions, "excluded": body.omitted
            });
            super::physical::record(&mut entry, &colliders[i]);
            if i > plans.len() {
                entry["free"] = json!(true);
            }
            records.push(entry);
        }
        let links = script
            .links()
            .filter_map(|(p, data)| {
                data.map(|(body, damping)| {
                    json!({
                        "group": p.group, "moving": body, "damping": damping
                    })
                })
            })
            .collect::<Vec<_>>();
        report["physics"] = json!({
            "gravity_m_s2": GRAVITY, "friction": f.friction, "coverage": f.coverage,
            "links": links, "base": f.base, "bodies": records
        });
        if !script.motors.is_empty() {
            report["physics"]["motors"] = json!(script.motors);
        }
        if !script.paths.segments.is_empty() {
            let (passed, clearance) =
                super::clearance::inspect(&script.paths, &tree, &plans, &axes, &named, &colliders)?;
            report["scope"] = if colliders
                .iter()
                .flatten()
                .any(|p| p.shape == super::physical::Collider::Cylinder)
            {
                json!(
                    "sampled rigid motion, declared properties and specified collider sweeps only"
                )
            } else {
                json!("sampled rigid motion, declared properties and specified box sweeps only")
            };
            report["clearance"] = clearance;
            report["passed"] = json!(passed);
            if !passed {
                return Ok(Inspection {
                    report,
                    resolved: None,
                });
            }
        }
    }
    if !script.sequences.is_empty() {
        super::sequence::bind(&mut script.sequences, &tree, rest)?;
        report["sequences"] = json!(script.sequences);
    }
    let resolved = Resolved {
        script,
        tree,
        authored: authored.ok_or("missing authored configuration")?,
        bodies,
        start,
        limit,
        named,
    };
    Ok(Inspection {
        report,
        resolved: Some(Verified::Assembly(Box::new(resolved))),
    })
}
