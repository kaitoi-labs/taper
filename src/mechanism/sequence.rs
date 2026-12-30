//! Declarative motor targets. Only a simulator can verify the observed outcome.
use super::{assembly::Tree, physical::Body, pose, script::Script};
use crate::{
    design::valid_name,
    eval::Scene,
    language::{angle_literal, length_literal, split, Statement},
    Result,
};
use serde::Serialize;
use std::collections::BTreeMap;

pub(super) type Sequences = BTreeMap<String, Vec<Step>>;

#[derive(Serialize)]
pub(super) struct Step {
    pose: String,
    ms: u32,
    #[serde(flatten)]
    check: Check,
}

#[derive(Serialize)]
#[serde(tag = "action", rename_all = "lowercase")]
enum Check {
    Move,
    Grip {
        load: String,
        pads: [String; 2],
        drift: f64,
        #[serde(skip_serializing_if = "Option::is_none")]
        rotation: Option<f64>,
    },
    Lift {
        height: f64,
    },
    Release {
        #[serde(skip_serializing_if = "Option::is_none")]
        place: Option<Placement>,
    },
}

#[derive(Serialize)]
struct Placement {
    part: String,
    support: String,
    marker: String,
    within: f64,
    clear: f64,
    xy: [f64; 2],
}

// Resolve the authored datum, independent of the display mesh origin or mass.
pub(super) fn bind(sequences: &mut Sequences, tree: &Tree, scene: &Scene) -> Result<()> {
    for step in sequences.values_mut().flatten() {
        if let Check::Release { place: Some(p) } = &mut step.check {
            if tree.owner.get(&p.marker) != Some(&tree.parent.len()) {
                return Err(format!(
                    "placement marker {} must be a fixed part",
                    p.marker
                ));
            }
            let [x, y, _] = pose::part_frame(pose::find(scene, &p.marker)?).origin;
            p.xy = [x, y];
        }
    }
    Ok(())
}

fn collider(body: &Body, part: &str) -> bool {
    body.contact_boxes
        .iter()
        .chain(&body.contact_cylinders)
        .any(|p| p == part)
}

fn positive(value: &str) -> Result<f64> {
    let mm = length_literal(value)?.mm();
    if mm <= 0. {
        return Err("expected a positive sequence length".into());
    }
    Ok(mm)
}

fn pad<'a>(s: &'a Script, part: &str) -> Result<&'a str> {
    let mut links = s
        .links()
        .filter(|(_, physics)| physics.is_some_and(|(b, _)| collider(b, part)));
    let (plan, _) = links
        .next()
        .ok_or_else(|| format!("unknown moving pad collider {part}"))?;
    if links.next().is_some() || !s.motors.contains_key(&plan.group) {
        return Err(format!("pad {part} requires one motorized link"));
    }
    Ok(&plan.group)
}

fn rotation_limit(args: &[&str]) -> Result<Option<f64>> {
    match args {
        [] => Ok(None),
        ["rotation", angle] => {
            let degrees = angle_literal(angle)?;
            if degrees > 0. && degrees < 180. {
                Ok(Some(degrees))
            } else {
                Err("rotation limit must be between 0deg and 180deg, exclusive".into())
            }
        }
        _ => Err("expected optional rotation ANGLE after grip drift".into()),
    }
}

fn placement(s: &Script, steps: &[Step], args: &[&str]) -> Result<Placement> {
    let [part, "on", support, "at", marker, "within", tol, "clear", gap] = args else {
        return Err("expected release PART on SUPPORT at MARK within TOL clear GAP".into());
    };
    let load = steps
        .iter()
        .rev()
        .find_map(|step| match &step.check {
            Check::Grip { load, .. } => Some(load),
            _ => None,
        })
        .ok_or("placement requires a grip")?;
    if !s.loose.iter().any(|b| &b.name == load && collider(b, part)) {
        return Err(format!("{part} must be a collider of {load}"));
    }
    if !s
        .first
        .physics
        .as_ref()
        .is_some_and(|f| collider(&f.base, support))
    {
        return Err(format!("{support} must be a fixed support collider"));
    }
    Ok(Placement {
        part: part.to_string(),
        support: support.to_string(),
        marker: marker.to_string(),
        within: positive(tol)?,
        clear: positive(gap)?,
        xy: [0.; 2],
    })
}

pub(super) fn parse(s: &Script, fields: &[Statement], line: &mut usize) -> Result<Sequences> {
    let mut sequences = Sequences::new();
    for (i, field) in fields
        .iter()
        .filter(|f| f.code.split_whitespace().next() == Some("sequence"))
        .enumerate()
    {
        *line = field.first;
        if i >= 64 || s.motors.is_empty() {
            return Err("sequences require motors and allow up to 64 steps in total".into());
        }
        let words = split(&field.code, ' ')?;
        let ["sequence", name, pose, duration, rest @ ..] = words.as_slice() else {
            return Err("expected sequence NAME POSE TIMEms [check]".into());
        };
        if !valid_name(name)
            || !s
                .links()
                .all(|(p, _)| p.poses.iter().any(|q| q.name == *pose))
        {
            return Err(format!("invalid sequence name or unknown pose {pose}"));
        }
        let ms = duration
            .strip_suffix("ms")
            .and_then(|v| v.parse::<u32>().ok())
            .filter(|n| (100..=60000).contains(n))
            .ok_or("expected 100ms to 60000ms")?;
        let steps = sequences.entry(name.to_string()).or_default();
        let last = steps
            .iter()
            .rev()
            .find(|x| !matches!(x.check, Check::Move))
            .map(|x| &x.check);
        let check =
            match (last, rest) {
                (Some(Check::Grip { .. }), ["lift", height]) => Check::Lift {
                    height: positive(height)?,
                },
                (Some(Check::Grip { .. }), _) => return Err("grip must be followed by lift".into()),
                (Some(Check::Lift { .. }), ["release"]) => Check::Release { place: None },
                (Some(Check::Lift { .. }), ["release", args @ ..]) => Check::Release {
                    place: Some(placement(s, steps, args)?),
                },
                (None | Some(Check::Release { .. }), ["grip", body, a, b, limit, extra @ ..]) => {
                    if !s.loose.iter().any(|x| x.name == *body) || pad(s, a)? == pad(s, b)? {
                        return Err(
                            "grip needs a loose body and two distinct motorized pad links".into(),
                        );
                    }
                    Check::Grip {
                        load: body.to_string(),
                        pads: [a.to_string(), b.to_string()],
                        drift: positive(limit)?,
                        rotation: rotation_limit(extra)?,
                    }
                }
                (_, []) => Check::Move,
                _ => return Err(
                    "expected grip BODY PAD PAD DRIFT [rotation ANGLE], lift HEIGHT, then release"
                        .into(),
                ),
            };
        steps.push(Step {
            pose: pose.to_string(),
            ms,
            check,
        });
    }
    if sequences
        .values()
        .any(|v| matches!(v.last().map(|x| &x.check), Some(Check::Grip { .. })))
    {
        return Err("grip must be followed by lift".into());
    }
    Ok(sequences)
}
