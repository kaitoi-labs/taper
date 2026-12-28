//! Joint and pose declarations. Resolve the limits in the actual design, after edits.
use crate::{
    design::{valid_name, Point},
    report, Result,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Hinge,
    Slide,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Datum {
    pub part: String,
    pub axis: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Site {
    pub name: String,
    pub part: String,
    pub offset_mm: Point,
    pub normal_axis: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pose {
    pub name: String,
    pub fraction: f64,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub name: String,
    pub kind: Kind,
    pub group: String,
    pub driver: String,
    pub stop: String,
    pub fixed: Datum,
    #[serde(default)]
    pub bearings: Vec<Datum>,
    pub site: Site,
    pub poses: Vec<Pose>,
}
impl Plan {
    pub fn unit(&self) -> &'static str {
        match self.kind {
            Kind::Hinge => "deg",
            Kind::Slide => "mm",
        }
    }
    pub fn validate(&self) -> Result<()> {
        if self.driver == self.stop
            || ![
                &self.name,
                &self.group,
                &self.driver,
                &self.stop,
                &self.site.name,
            ]
            .into_iter()
            .all(|s| valid_name(s))
        {
            return Err("invalid names or driver/stop binding".into());
        }
        let mut bearing_parts = BTreeSet::new();
        if (self.kind == Kind::Hinge) == self.bearings.is_empty()
            || self.bearings.iter().any(|d| !bearing_parts.insert(&d.part))
        {
            return Err("supply distinct bearings for a hinge only".into());
        }
        if self.site.offset_mm.iter().any(|v| !v.is_finite()) {
            return Err("invalid site".into());
        }
        if self.poses.len() > 128 {
            return Err("use at most 128 named poses".into());
        }
        let mut names = BTreeSet::new();
        for p in &self.poses {
            if !valid_name(&p.name)
                || !p
                    .name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'_')
                || !names.insert(p.name.to_ascii_lowercase())
            {
                return Err("invalid or duplicate pose name".into());
            }
            if !(0.0..=1.0).contains(&p.fraction) {
                return Err(format!("pose {} outside travel", p.name));
            }
        }
        if ![0., 1.]
            .iter()
            .all(|q| self.poses.iter().any(|p| p.fraction == *q))
        {
            return Err("name both endpoints".into());
        }
        Ok(())
    }
    pub fn limits(&self, source: &str) -> Result<(f64, f64)> {
        self.resolve(&report::params(source)?)
    }
    pub(super) fn resolve(&self, params: &serde_json::Value) -> Result<(f64, f64)> {
        let value =
            |key: &str| {
                params.as_array()?.iter().find(|v| {
                    v["name"] == key && v["kind"] == "param" && v["unit"] == self.unit()
                })?["value"]
                    .as_f64()
            };
        let get = |key: &str| {
            value(key).ok_or_else(|| format!("expected a {} parameter for {key}", self.unit()))
        };
        let q = get(&self.driver)?;
        let limit = get(&self.stop)?;
        if limit <= 0.0 || !limit.is_finite() || (self.kind == Kind::Hinge && limit > 360.) {
            return Err("invalid upper stop".into());
        }
        if !(0.0..=limit).contains(&q) {
            return Err(format!(
                "{} exceeds travel 0..{limit}{}",
                self.driver,
                self.unit()
            ));
        }
        Ok((q, limit))
    }
}
