//! Version the envelope once. Every key resolves inside the explicitly supplied design.
use super::{
    physical::Description,
    plan::Plan,
    probes::{Grip, Stop},
};
use crate::Result;
use serde::{Deserialize, Deserializer};
use std::collections::BTreeSet;

// An absent section means opt out. Reject explicit nulls so damaged data cannot skip a check.
pub(super) fn present<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spec {
    pub version: u8,
    pub design: String,
    pub joint: Plan,
    #[serde(default, deserialize_with = "present")]
    pub physics: Option<Description>,
    #[serde(default, deserialize_with = "present")]
    pub grasp: Option<Grip>,
    #[serde(default, deserialize_with = "present")]
    pub checks: Option<Checks>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Checks {
    #[serde(default)]
    pub obstacles: Vec<Obstacle>,
    #[serde(default, deserialize_with = "present")]
    pub test_stop: Option<Stop>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Obstacle {
    pub part: String,
    #[serde(default, deserialize_with = "present")]
    pub contact_at_end: Option<String>,
}
impl Spec {
    pub fn parse(input: &str) -> Result<Self> {
        let value: Self = serde_json::from_str(input).map_err(|e| format!("mechanism: {e}"))?;
        value.validate()
    }

    pub(super) fn validate(self) -> Result<Self> {
        let value = self;
        if value.version != 1 {
            return Err(format!("unsupported mechanism version {}", value.version));
        }
        value.joint.validate()?;
        if let Some(g) = &value.grasp {
            g.validate()?
        }
        if let Some(c) = &value.checks {
            let mut names = BTreeSet::new();
            if (c.test_stop.is_none() && c.obstacles.is_empty())
                || c.obstacles.len() > 32
                || c.obstacles.iter().any(|o| !names.insert(&o.part))
            {
                return Err("checks require a test stop or distinct obstacles (up to 32)".into());
            }
            if let Some(stop) = &c.test_stop {
                if !stop.size_mm.iter().all(|d| d.is_finite() && *d > 0.)
                    || !stop.point_mm.iter().all(|v| v.is_finite())
                {
                    return Err("invalid test fixture dimensions".into());
                }
                if let Some(b) = stop.held {
                    b.validate()?
                }
            }
        }
        Ok(value)
    }
}
