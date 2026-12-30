//! Native declarations lower directly to the same types as companion descriptions.
//! Local dimensions are fixed on their part. Travel and limits refer to script parameters.
use super::{
    clearance::{Limit, Segment},
    overrides::{Override, Property, Target},
    physical::{check_source, Body, Description, Material, Quantity},
    plan::{Datum, Kind, Plan, Pose, Site},
    probes::{Grip, Stop},
    schema::{Checks, Obstacle, Spec},
};
use crate::{
    design::Point,
    language::{length_literal, reveal, split, Statement},
    Result,
};
use std::collections::BTreeMap;

fn once<T>(slot: &mut Option<T>, value: T, key: &str) -> Result<()> {
    if slot.replace(value).is_some() {
        return Err(format!("duplicate {key}"));
    }
    Ok(())
}

fn number(s: &str) -> Result<f64> {
    s.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("invalid number {s}"))
}

fn list(s: &str) -> Result<Vec<&str>> {
    let items = s
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
        .ok_or("expected (items)")?;
    let fields: Vec<_> = items.split(',').map(str::trim).collect();
    if fields.iter().any(|v| v.is_empty()) {
        return Err("empty item in list".into());
    }
    Ok(fields)
}

fn point(s: &str) -> Result<Point> {
    let fields = list(s)?;
    let [x, y, z] = fields.as_slice() else {
        return Err("expected three lengths".into());
    };
    Ok([
        length_literal(x)?.mm(),
        length_literal(y)?.mm(),
        length_literal(z)?.mm(),
    ])
}

fn quantity(raw: &str, suffix: &str, note: &str) -> Result<Quantity> {
    let value = number(
        raw.strip_suffix(suffix)
            .ok_or_else(|| format!("expected {suffix}"))?,
    )?;
    let (origin, source) = provenance(note)?;
    Ok(Quantity {
        value,
        unit: if suffix.is_empty() { "1" } else { suffix }.into(),
        origin,
        source,
    })
}

fn provenance(note: &str) -> Result<(String, String)> {
    let (origin, rest) = note
        .split_once("(\"")
        .ok_or("expected provenance such as estimated(\"source\")")?;
    let source = rest.strip_suffix("\")").ok_or("expected quoted source")?;
    let source = reveal(source);
    check_source(origin, &source)?;
    Ok((origin.into(), source))
}

fn property(op: &str, fields: &[&str]) -> Result<Override> {
    let (target, raw, note) = match fields {
        [part, raw, note] => {
            let ids = list(part)?;
            let [name] = ids.as_slice() else {
                return Err("expected one mass contributor".into());
            };
            (Target::Part(name.to_string()), *raw, *note)
        }
        ["in", frame, raw, note] => (Target::BodyIn(frame.to_string()), *raw, *note),
        _ => {
            return Err(format!(
                "expected {op} BODY (PART) or {op} BODY in FRAME, value and source"
            ))
        }
    };
    let value = if op == "center" {
        Property::CenterMm(point(raw)?)
    } else {
        let items = list(raw.strip_suffix("kg*m2").ok_or("expected kg*m2")?)?;
        let [xx, yy, zz, xy, xz, yz] = items.as_slice() else {
            return Err("expected inertia (xx,yy,zz,xy,xz,yz)kg*m2".into());
        };
        Property::InertiaKgM2([
            number(xx)?,
            number(yy)?,
            number(zz)?,
            number(xy)?,
            number(xz)?,
            number(yz)?,
        ])
    };
    let (origin, source) = provenance(note)?;
    Ok(Override {
        target,
        value,
        origin,
        source,
    })
}

/// A force-limited position servo. Gains use SI units for the attached joint.
#[derive(serde::Serialize)]
pub(super) struct Motor {
    pub kp: f64,
    pub kv: f64,
    pub limit: f64,
    unit: String,
    origin: String,
    source: String,
}

impl Motor {
    fn parse(kind: Kind, args: [&str; 4]) -> Result<Self> {
        let [gain, drag, effort, note] = args;
        let (kp, kv, unit) = match kind {
            Kind::Slide => ("N/m", "N*s/m", "N"),
            Kind::Hinge => ("N*m/rad", "N*m*s/rad", "N*m"),
        };
        let value = |s: &str, suffix: &str| {
            number(
                s.strip_suffix(suffix)
                    .ok_or_else(|| format!("expected motor value in {suffix}"))?,
            )
        };
        let (kp, kv, limit) = (value(gain, kp)?, value(drag, kv)?, value(effort, unit)?);
        if kp <= 0. || kv < 0. || limit <= 0. {
            return Err(
                "motor requires positive gain and effort limit and nonnegative damping".into(),
            );
        }
        let (origin, source) = provenance(note)?;
        Ok(Self {
            kp,
            kv,
            limit,
            unit: unit.into(),
            origin,
            source,
        })
    }
}

#[derive(Default)]
struct Physics {
    coverage: Option<String>,
    base: Option<Body>,
    moving: Option<Body>,
    loose: Vec<Body>,
    contributions: Vec<(String, Material)>,
    overrides: Vec<(String, Override)>,
    friction: Option<Quantity>,
    damping: Option<Quantity>,
}

impl Physics {
    fn moving_body(&mut self) -> Result<Body> {
        let mut moving = self.moving.take().ok_or("missing moving body")?;
        fn body<'a>(
            base: &'a mut Option<Body>,
            moving: &'a mut Body,
            loose: &'a mut [Body],
            name: &str,
        ) -> Result<&'a mut Body> {
            if moving.name == name {
                return Ok(moving);
            }
            base.iter_mut()
                .chain(loose)
                .find(|b| b.name == name)
                .ok_or_else(|| format!("unknown body {name}"))
        }
        for (name, material) in self.contributions.drain(..) {
            body(&mut self.base, &mut moving, &mut self.loose, &name)?
                .contributions
                .push(material);
        }
        for (name, item) in self.overrides.drain(..) {
            body(&mut self.base, &mut moving, &mut self.loose, &name)?
                .overrides
                .push(item);
        }
        Ok(moving)
    }
    fn finish(mut self) -> Result<(Description, Vec<Body>)> {
        let moving = self.moving_body()?;
        let base = self.base.ok_or("missing base body")?;
        Ok((
            Description {
                coverage: self.coverage.ok_or("expected coverage all or selected")?,
                base,
                moving,
                friction: self.friction.ok_or("missing friction")?,
                damping: self.damping.ok_or("missing damping")?,
            },
            self.loose,
        ))
    }
}

const MAX_JOINTS: usize = 8;

pub(super) struct Script {
    pub(super) name: String,
    pub(super) first: Spec,
    pub(super) other: Vec<Link>,
    pub(super) loose: Vec<Body>,
    pub(super) motors: BTreeMap<String, Motor>,
    pub(super) sequences: super::sequence::Sequences,
    pub(super) paths: super::clearance::Paths,
}
impl Script {
    pub(super) fn links(&self) -> impl Iterator<Item = (&Plan, Option<(&Body, &Quantity)>)> {
        let first = &self.first;
        std::iter::once((
            &first.joint,
            first.physics.as_ref().map(|f| (&f.moving, &f.damping)),
        ))
        .chain(
            self.other
                .iter()
                .map(|l| (&l.joint, l.physics.as_ref().map(|(b, q)| (b, q)))),
        )
    }
}
pub(super) struct Link {
    pub joint: Plan,
    pub physics: Option<(Body, Quantity)>,
}

struct Section {
    motor: Option<Motor>,
    joint: Plan,
    physics: Option<Physics>,
    grasp: Option<Grip>,
    checks: Option<Checks>,
}

pub(super) fn read(source: &str) -> Result<Option<Script>> {
    let mut script = None;
    crate::language::read_motion(source, &mut |design, name, fields, line| {
        script = Some(parse(design, name, fields, line)?);
        Ok(())
    })?;
    Ok(script)
}

fn parse(design: &str, name: &str, fields: &[Statement], line: &mut usize) -> Result<Script> {
    // The original single joint may appear anywhere in the block. Only a subsequent
    // hinge or slide begins a new section. Group nesting supplies the actual parent.
    let mut cuts = fields
        .iter()
        .enumerate()
        .filter_map(|(i, f)| {
            matches!(f.code.split_whitespace().next(), Some("slide" | "hinge")).then_some(i)
        })
        .skip(1);
    let end = cuts.next().unwrap_or(fields.len());
    let mut paths = super::clearance::Paths::default();
    let first = section(name, &fields[..end], line, &mut paths)?;
    let mut motors = BTreeMap::new();
    if let Some(drive) = first.motor {
        motors.insert(first.joint.group.clone(), drive);
    }
    let (physics, loose) = match first.physics {
        Some(data) => {
            let (desc, free) = data.finish()?;
            (Some(desc), free)
        }
        None => (None, Vec::new()),
    };
    let mut first = Spec {
        version: 1,
        design: design.into(),
        joint: first.joint,
        physics,
        grasp: first.grasp,
        checks: first.checks,
    }
    .validate()?;
    let mut other = Vec::new();
    if end != fields.len() {
        if first.grasp.is_some() || first.checks.is_some() {
            return Err("grasp and obstacle checks require a single joint".into());
        }
        first.joint.name.clone_from(&first.joint.group);
        let mut start = end;
        for end in cuts.chain([fields.len()]) {
            if other.len() + 1 >= MAX_JOINTS {
                return Err(format!("at most {MAX_JOINTS} joints per mechanism"));
            }
            let mut part = section(name, &fields[start..end], line, &mut paths)?;
            if part.grasp.is_some() || part.checks.is_some() {
                return Err("grasp and obstacle checks require a single joint".into());
            }
            part.joint.name.clone_from(&part.joint.group);
            part.joint.validate()?;
            let physics = match (first.physics.is_some(), part.physics) {
                (false, None) => None,
                (true, Some(mut x)) => {
                    if !x.loose.is_empty() {
                        return Err("declare loose bodies only on the first joint".into());
                    }
                    if x.coverage.is_some() || x.base.is_some() || x.friction.is_some() {
                        return Err(
                            "declare base, coverage and friction only on the first joint".into(),
                        );
                    }
                    Some((x.moving_body()?, x.damping.ok_or("missing damping")?))
                }
                _ => return Err("provide physics for every joint or none".into()),
            };
            if let Some(drive) = part.motor {
                motors.insert(part.joint.group.clone(), drive);
            }
            other.push(Link {
                joint: part.joint,
                physics,
            });
            start = end;
        }
    }
    if !paths.segments.is_empty() && first.physics.is_none() {
        return Err("sweep requires declared collision shapes".into());
    }
    if paths.segments.is_empty() && !paths.allowed.is_empty() {
        return Err("allow_contact requires a sweep".into());
    }
    if !motors.is_empty() && first.physics.is_none() {
        return Err("motor requires joint physics".into());
    }
    if !loose.is_empty() && !paths.segments.is_empty() {
        return Err("a prescribed sweep cannot predict loose body motion".into());
    }
    if (!loose.is_empty() || !motors.is_empty())
        && (first.grasp.is_some() || first.checks.is_some())
    {
        return Err(
            "grasp and obstacle probes require a passive joint without loose bodies".into(),
        );
    }
    let mut script = Script {
        sequences: Default::default(),
        loose,
        motors,
        name: name.into(),
        first,
        other,
        paths,
    };
    script.sequences = super::sequence::parse(&script, fields, line)?;
    Ok(script)
}

fn sweep(poses: [String; 2], mut rest: &[&str]) -> Result<Segment> {
    let mut touch = Vec::new();
    while let ["touch", a, b, tail @ ..] = rest {
        let mut pair = [a.to_string(), b.to_string()];
        pair.sort();
        if a == b || touch.contains(&pair) || touch.len() >= 16 {
            return Err("expected up to 16 distinct touch pairs of different colliders".into());
        }
        touch.push(pair);
        rest = tail;
    }
    if !touch.is_empty() && !rest.is_empty() {
        return Err("use touch PART_A PART_B for each required contact on this sweep".into());
    }
    Ok(Segment {
        poses,
        touch,
        limit: margin(rest)?,
    })
}

fn margin(rest: &[&str]) -> Result<Option<Limit>> {
    Ok(match rest {
        [] => None,
        ["clearance", value, scope @ ..] => {
            let mm = length_literal(value)?.mm();
            if mm <= 0. {
                return Err("sweep clearance must be positive".into());
            }
            let between = match scope {
                [] => None,
                ["between", a, b] if a != b => {
                    let mut pair = [a.to_string(), b.to_string()];
                    pair.sort();
                    Some(pair)
                }
                _ => return Err("expected between PART_A PART_B".into()),
            };
            Some(Limit { mm, between })
        }
        _ => return Err("expected clearance LENGTH [between PART_A PART_B]".into()),
    })
}

fn section(
    name: &str,
    fields: &[Statement],
    line: &mut usize,
    paths: &mut super::clearance::Paths,
) -> Result<Section> {
    let mut joint = None;
    let mut fixed = None;
    let mut bearings = Vec::new();
    let mut site = None;
    let mut poses = Vec::new();
    let mut physics = None;
    let mut motor = None;
    let mut grasp = None;
    let mut test_stop = None;
    let mut obstacles = Vec::new();
    for field in fields {
        *line = field.first;
        let words = split(&field.code, ' ')?;
        match words.as_slice() {
            ["sequence", ..] => {} // Resolved after collecting all joints.
            ["sweep", from, to, rest @ ..] => {
                let poses = [from.to_string(), to.to_string()];
                let segment = sweep(poses, rest)?;
                if paths.segments.len() >= 16
                    || paths
                        .segments
                        .iter()
                        .any(|s| s.poses == segment.poses && s.between() == segment.between())
                {
                    return Err("expected at most 16 distinct sweeps and pair scopes".into());
                }
                paths.segments.push(segment);
            }
            ["allow_contact", a, b] => {
                let mut pair = [a.to_string(), b.to_string()];
                pair.sort();
                if a == b || !paths.allowed.insert(pair) {
                    return Err("expected a unique pair of different colliders".into());
                }
            }
            [op @ ("hinge" | "slide"), group, "by", driver, "to", stop] => {
                let kind = if *op == "hinge" {
                    Kind::Hinge
                } else {
                    Kind::Slide
                };
                once(
                    &mut joint,
                    (
                        kind,
                        group.to_string(),
                        driver.to_string(),
                        stop.to_string(),
                    ),
                    "joint",
                )?;
            }
            [op @ ("axis" | "bearing"), part, axis] => {
                let datum = Datum {
                    part: part.to_string(),
                    axis: axis.to_string(),
                };
                if *op == "axis" {
                    once(&mut fixed, datum, op)?;
                } else {
                    bearings.push(datum);
                }
            }
            ["site", label, part, offset, axis] => once(
                &mut site,
                Site {
                    name: label.to_string(),
                    part: part.to_string(),
                    offset_mm: point(offset)?,
                    normal_axis: axis.to_string(),
                },
                "site",
            )?,
            ["pose", label, fraction] => poses.push(Pose {
                name: label.to_string(),
                fraction: number(fraction)?,
            }),
            ["coverage", scope @ ("all" | "selected")] => {
                let p = physics.get_or_insert_with(Physics::default);
                once(&mut p.coverage, format!("{scope} solids"), "coverage")?;
            }
            ["motor", kp, kv, "limit", effort, note] => {
                once(&mut motor, [*kp, *kv, *effort, *note], "motor")?;
            }
            [role @ ("base" | "moving" | "loose"), body, mode @ ("boxes" | "colliders"), parts @ ..]
                if !parts.is_empty() =>
            {
                let (mut contact_boxes, mut contact_cylinders) = (Vec::new(), Vec::new());
                for &item in parts {
                    if *mode == "boxes" {
                        contact_boxes.push(item.to_string());
                    } else {
                        let (kind, arg) = item
                            .split_once('(')
                            .ok_or("expected box(PART) or cylinder(PART)")?;
                        let name = arg
                            .strip_suffix(')')
                            .filter(|s| !s.is_empty())
                            .ok_or("missing collider part")?;
                        match kind {
                            "box" => contact_boxes.push(name.to_owned()),
                            "cylinder" => contact_cylinders.push(name.to_owned()),
                            _ => return Err(format!("unknown collision shape {kind}")),
                        }
                    }
                }
                let p = physics.get_or_insert_with(Physics::default);
                let data = Body {
                    name: body.to_string(),
                    contact_boxes,
                    contact_cylinders,
                    contributions: Vec::new(),
                    overrides: Vec::new(),
                };
                match *role {
                    "base" => once(&mut p.base, data, role)?,
                    "moving" => once(&mut p.moving, data, role)?,
                    _ if p.loose.len() >= 8 => {
                        return Err("at most 8 loose bodies per mechanism".into())
                    }
                    _ => p.loose.push(data),
                }
            }
            [op @ ("mass" | "density"), body, parts, raw, note] => {
                let unit = if *op == "mass" { "kg" } else { "kg/m3" };
                let p = physics.get_or_insert_with(Physics::default);
                p.contributions.push((
                    body.to_string(),
                    Material {
                        parts: list(parts)?.into_iter().map(String::from).collect(),
                        quantity: quantity(raw, unit, note)?,
                    },
                ));
            }
            [op @ ("center" | "inertia"), body, fields @ ..] => {
                let p = physics.get_or_insert_with(Physics::default);
                p.overrides.push((body.to_string(), property(op, fields)?));
            }
            ["friction", raw, note] => {
                let p = physics.get_or_insert_with(Physics::default);
                once(&mut p.friction, quantity(raw, "", note)?, "friction")?;
            }
            ["damping", raw, note] => {
                let unit = if raw.ends_with("N*m*s/rad") {
                    "N*m*s/rad"
                } else {
                    "N*s/m"
                };
                let p = physics.get_or_insert_with(Physics::default);
                once(&mut p.damping, quantity(raw, unit, note)?, "damping")?;
            }
            ["grasp", kind, "offset", offset, "pads", size, "approach", reach, "probe", probe] => {
                once(
                    &mut grasp,
                    Grip {
                        kind: kind.to_string(),
                        offset_mm: point(offset)?,
                        pad_mm: point(size)?,
                        approach_mm: length_literal(reach)?.mm(),
                        probe_mm: point(probe)?,
                    },
                    "grasp",
                )?
            }
            ["test_stop", part, at, axis, "size", size] => once(
                &mut test_stop,
                Stop {
                    part: part.to_string(),
                    point_mm: point(at)?,
                    axis: axis.to_string(),
                    size_mm: point(size)?,
                    held: None,
                },
                "test_stop",
            )?,
            ["obstacle", part] | ["obstacle", part, "touch", _] => obstacles.push(Obstacle {
                part: part.to_string(),
                contact_at_end: words.get(3).map(|s| s.to_string()),
            }),
            _ => return Err(format!("invalid mechanism field: {}", reveal(&field.code))),
        }
    }
    let (kind, group, driver, stop) = joint.ok_or("missing hinge or slide")?;
    let joint = Plan {
        name: name.into(),
        kind,
        group,
        driver,
        stop,
        fixed: fixed.ok_or("missing fixed axis")?,
        bearings,
        site: site.ok_or("missing moving site")?,
        poses,
    };
    Ok(Section {
        motor: motor.map(|args| Motor::parse(kind, args)).transpose()?,
        joint,
        physics,
        grasp,
        checks: (test_stop.is_some() || !obstacles.is_empty()).then_some(Checks {
            test_stop,
            obstacles,
        }),
    })
}
