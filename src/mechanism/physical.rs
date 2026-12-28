//! Body and material declarations. Keep mass contributors independent of proxy shapes.
use super::{
    moments::{Properties, Shape},
    overrides::{Bound, Override, Whole},
    plan::{Kind, Plan},
    pose::{find, part_frame, Binding},
};
use crate::{
    design::{valid_name, Point},
    eval::Scene,
    Result,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Description {
    pub coverage: String,
    pub(super) base: Body,
    pub(super) moving: Body,
    pub friction: Quantity,
    pub damping: Quantity,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Body {
    pub(super) name: String,
    #[serde(default)]
    pub(super) contact_boxes: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) contact_cylinders: Vec<String>,
    pub(super) contributions: Vec<Material>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) overrides: Vec<Override>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Material {
    pub(super) parts: Vec<String>,
    pub(super) quantity: Quantity,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Quantity {
    pub value: f64,
    pub(super) unit: String,
    pub origin: String,
    pub(super) source: String,
}
impl Quantity {
    fn check(&self, units: &[&str], allow_zero: bool) -> Result<()> {
        if !units.contains(&self.unit.as_str())
            || !self.value.is_finite()
            || self.value < 0.
            || (!allow_zero && self.value == 0.)
        {
            return Err(format!(
                "expected a valid quantity in {}",
                units.join(" or ")
            ));
        }
        check_source(&self.origin, &self.source)
    }
}
pub(super) fn check_source(origin: &str, source: &str) -> Result<()> {
    if !matches!(origin, "estimated" | "measured" | "calculated") || source.trim().is_empty() {
        return Err("missing provenance".into());
    }
    Ok(())
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Collider {
    LocalBounds,
    Cylinder,
}

#[derive(Serialize)]
pub struct Proxy<'a> {
    pub part: &'a str,
    #[serde(flatten)]
    pub pose: super::probes::BoxPose,
    pub(super) shape: Collider,
}

// Keep the original output for box-only clients. A cylinder must never be
// silently consumed as a box by an existing reader.
pub(super) fn record(target: &mut Value, parts: &[Proxy<'_>]) {
    // Body::bind stores boxes first, so recording each pose needs no regrouping.
    let (boxes, cylinders) =
        parts.split_at(parts.partition_point(|p| p.shape == Collider::LocalBounds));
    target["boxes"] = json!(boxes);
    if !cylinders.is_empty() {
        target["cylinders"] = json!(cylinders);
    }
}

struct LocalCollider {
    part: String,
    mid: Point,
    size: Point,
    shape: Collider,
}

pub struct BodyData {
    pub label: String,
    pub omitted: Vec<String>,
    pub contributions: Vec<Value>,
    parts: Vec<(String, Shape, f64)>,
    colliders: Vec<LocalCollider>,
    whole: Option<Box<Whole>>,
}
impl BodyData {
    pub fn sample(&self, s: &Scene) -> Result<Properties> {
        let mut values = Vec::with_capacity(self.parts.len());
        for (name, shape, mass) in &self.parts {
            values.push(shape.locate(part_frame(find(s, name)?), *mass))
        }
        let mut properties = Properties::combine(&values)?;
        if let Some(whole) = &self.whole {
            whole.apply(s, &mut properties)?;
        }
        Ok(properties)
    }
    pub fn proxies(&self, s: &Scene) -> Result<Vec<Proxy<'_>>> {
        self.colliders
            .iter()
            .map(|local| {
                let f = part_frame(find(s, &local.part)?);
                Ok(Proxy {
                    part: &local.part,
                    pose: super::probes::BoxPose {
                        center_mm: f.point(local.mid),
                        axes: f.axes,
                        size_mm: local.size,
                    },
                    shape: local.shape,
                })
            })
            .collect()
    }
}
impl Body {
    pub(super) fn bind(
        &self,
        members: BTreeSet<String>,
        meshes: &mut super::Meshes,
        complete: bool,
    ) -> Result<BodyData> {
        if !valid_name(&self.name)
            || self.contributions.is_empty()
            || (self.contact_boxes.is_empty() && self.contact_cylinders.is_empty())
        {
            return Err("name, mass sources and collision shapes required".into());
        }
        let mut overrides = Bound::bind(&self.overrides, &members)?;
        let mut cache = BTreeMap::new();
        let mut resolve = |id: &str| -> Result<Shape> {
            if !members.contains(id) {
                return Err(format!("{} cannot bind {id}", self.name));
            }
            if let Some(&v) = cache.get(id) {
                return Ok(v);
            }
            let mesh = meshes.get(id)?;
            let v = Shape::integrate(mesh).map_err(|e| format!("{id}: {e}"))?;
            cache.insert(id.to_owned(), v);
            Ok(v)
        };
        let mut seen = BTreeSet::new();
        let mut parts = vec![];
        let mut contributions = vec![];
        for material in &self.contributions {
            let q = &material.quantity;
            q.check(&["kg/m3", "kg"], false)?;
            if material.parts.is_empty() {
                return Err("empty mass source".into());
            }
            let mut region = vec![];
            let mut volume = 0.;
            for id in &material.parts {
                if !seen.insert(id.clone()) {
                    return Err(format!("duplicate mass for {id}"));
                }
                let part = resolve(id)?;
                volume += part.volume;
                region.push((id.clone(), part));
            }
            for (id, mut shape) in region {
                let kg = match q.unit.as_str() {
                    "kg" => q.value * (shape.volume / volume),
                    _ => shape.volume * q.value * 1e-9,
                };
                if let Some(local) = overrides.parts.remove(id.as_str()) {
                    if let Some(center) = local.center {
                        shape.center = center;
                    }
                    if let Some(i) = local.inertia {
                        shape.set_inertia(i, kg);
                    }
                }
                contributions
                    .push(json!({"part":id,"mass_kg":kg,"volume_mm3":shape.volume,"basis":q}));
                parts.push((id, shape, kg))
            }
        }
        if let Some(name) = overrides.parts.keys().next() {
            return Err(format!("no mass contribution for {name} on {}", self.name));
        }
        let omitted: Vec<_> = members.difference(&seen).cloned().collect();
        if complete && !omitted.is_empty() {
            return Err(format!("missing mass for {}", omitted[0]));
        }
        let mut colliders = vec![];
        seen.clear();
        for name in &self.contact_boxes {
            if !seen.insert(name.clone()) {
                return Err(format!("duplicate proxy for {name}"));
            }
            let q = resolve(name)?;
            colliders.push(LocalCollider {
                part: name.clone(),
                mid: q.mid,
                size: q.size,
                shape: Collider::LocalBounds,
            });
        }
        for name in &self.contact_cylinders {
            if !members.contains(name) || !seen.insert(name.clone()) {
                return Err(format!(
                    "duplicate or unavailable cylinder {name} on {}",
                    self.name
                ));
            }
            let (radius, height) = meshes.cylinder(name)?;
            colliders.push(LocalCollider {
                part: name.clone(),
                mid: [0., 0., height * 0.5],
                size: [radius * 2., radius * 2., height],
                shape: Collider::Cylinder,
            });
        }
        Ok(BodyData {
            label: self.name.clone(),
            omitted,
            contributions,
            parts,
            colliders,
            whole: overrides.whole,
        })
    }
}
impl Description {
    pub fn bind(
        &self,
        scene: &Scene,
        p: &Plan,
        b: &Binding,
        meshes: &mut super::Meshes,
    ) -> Result<(BodyData, BodyData)> {
        if self.base.name == self.moving.name {
            return Err("base and moving body need distinct names".into());
        }

        self.damping.check_damping(p.kind)?;
        let all = self.complete()?;
        let fixed = scene
            .parts()
            .iter()
            .filter(|v| !b.members.contains(&v.path))
            .map(|v| v.path.clone())
            .collect();
        Ok((
            self.base.bind(fixed, meshes, all)?,
            self.moving.bind(b.members.clone(), meshes, all)?,
        ))
    }
}

impl Quantity {
    pub(super) fn check_damping(&self, kind: Kind) -> Result<()> {
        self.check(
            if kind == Kind::Hinge {
                &["N*m*s/rad"]
            } else {
                &["N*s/m"]
            },
            true,
        )
    }
}
impl Description {
    pub(super) fn complete(&self) -> Result<bool> {
        self.friction.check(&["1"], true)?;
        Ok(match self.coverage.as_str() {
            "all solids" => true,
            "selected solids" => false,
            _ => return Err("specify coverage".into()),
        })
    }
}
