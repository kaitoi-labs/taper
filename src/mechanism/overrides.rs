//! Bind local mass properties once, before sampling the rigid motion.
use super::{
    moments::{dot, inertia, rotate, Matrix, Point, Properties},
    physical::check_source,
    pose::{find, part_frame},
};
use crate::{eval::Scene, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Target {
    Part(String),
    BodyIn(String),
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Property {
    CenterMm(Point),
    InertiaKgM2([f64; 6]),
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Override {
    pub target: Target,
    pub value: Property,
    pub origin: String,
    pub source: String,
}

#[derive(Default)]
pub(super) struct Local {
    pub center: Option<Point>,
    pub inertia: Option<Matrix>,
}

pub(super) struct Whole {
    frame: String,
    local: Local,
}

impl Whole {
    pub fn apply(&self, scene: &Scene, body: &mut Properties) -> Result<()> {
        let frame = part_frame(find(scene, &self.frame)?);
        if let Some(center) = self.local.center {
            body.center_mm = frame.point(center);
        }
        if let Some(i) = self.local.inertia {
            body.inertia_kg_m2 = rotate(frame, i);
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Bound<'a> {
    pub parts: BTreeMap<&'a str, Local>,
    pub whole: Option<Box<Whole>>,
}

impl<'a> Bound<'a> {
    pub fn bind(input: &'a [Override], members: &BTreeSet<String>) -> Result<Self> {
        let mut result = Self::default();
        for item in input {
            check_source(&item.origin, &item.source)?;
            let local = match &item.target {
                Target::Part(name) => result.parts.entry(name).or_default(),
                Target::BodyIn(name) => {
                    if !members.contains(name) {
                        return Err(format!("body cannot use frame {name}"));
                    }
                    let whole = result.whole.get_or_insert_with(|| {
                        Box::new(Whole {
                            frame: name.clone(),
                            local: Local::default(),
                        })
                    });
                    if whole.frame != *name {
                        return Err("use one part frame for the whole body".into());
                    }
                    &mut whole.local
                }
            };
            match item.value {
                Property::CenterMm(p) => {
                    if !dot(p, p).is_finite() || local.center.replace(p).is_some() {
                        return Err("expected one finite center of mass".into());
                    }
                }
                Property::InertiaKgM2(i) => {
                    if local.inertia.replace(inertia(i)?).is_some() {
                        return Err("duplicate inertia tensor".into());
                    }
                }
            }
        }
        if result.whole.is_some() && !result.parts.is_empty() {
            return Err("choose either part or whole-body overrides for each body".into());
        }
        Ok(result)
    }
}
