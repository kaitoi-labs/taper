//! A rigid-motion reference independent of the modeling language's Euler angles.
use super::moments::{add, cross, dot, scale, sub};
use super::plan::{Datum, Kind, Plan};
use crate::{
    design::Point,
    eval::{Instance, Scene},
    frame::Frame,
    Result,
};
use std::collections::{BTreeMap, BTreeSet};
fn norm(a: Point) -> f64 {
    dot(a, a).sqrt()
}
pub fn part_frame(p: &Instance) -> Frame {
    Frame {
        origin: p.frame.point(p.at),
        ..p.frame
    }
}
pub fn find<'a>(s: &'a Scene, name: &str) -> Result<&'a Instance> {
    s.parts()
        .iter()
        .find(|p| p.path == name)
        .ok_or_else(|| format!("unresolved part {name}"))
}
fn moving(s: &Scene, group: &str) -> Result<BTreeSet<String>> {
    let root = s
        .groups()
        .iter()
        .position(|g| g.name == group)
        .ok_or_else(|| format!("unresolved group {group}"))?;
    let mut found = BTreeSet::new();
    for p in s.parts() {
        let mut i = p.parent;
        while let Some(n) = i {
            if n == root {
                found.insert(p.path.clone());
                break;
            }
            i = s.groups()[n].parent;
        }
    }
    if found.is_empty() {
        return Err("empty moving group".into());
    }
    Ok(found)
}
#[derive(Debug)]
pub struct Axis {
    pub o: Point,
    pub u: Point,
}
pub fn direction(f: Frame, axis: &str) -> Result<Point> {
    let (sign, index) = match axis {
        "x" => (1., 0),
        "y" => (1., 1),
        "z" => (1., 2),
        "-x" => (-1., 0),
        "-y" => (-1., 1),
        "-z" => (-1., 2),
        _ => return Err(format!("invalid local axis {axis}")),
    };
    Ok(scale(f.axes[index], sign))
}
impl Axis {
    pub(super) fn from(s: &Scene, d: &Datum) -> Result<Self> {
        let f = part_frame(find(s, &d.part)?);
        if f.reflected {
            return Err(format!("reflected axis on {}", d.part));
        }
        Ok(Self {
            o: f.origin,
            u: direction(f, &d.axis)?,
        })
    }
    pub(super) fn transform(&self, k: Kind, q: f64, f: Frame) -> Frame {
        if k == Kind::Slide {
            return Frame {
                origin: add(f.origin, scale(self.u, q)),
                ..f
            };
        }
        let (sn, cs) = q.to_radians().sin_cos();
        let rot = |v| {
            add(
                add(scale(v, cs), scale(cross(self.u, v), sn)),
                scale(self.u, (1. - cs) * dot(self.u, v)),
            )
        };
        Frame {
            origin: add(self.o, rot(sub(f.origin, self.o))),
            axes: f.axes.map(rot),
            ..f
        }
    }
}
pub struct Binding {
    pub axis: Axis,
    pub members: BTreeSet<String>,
    rest: BTreeMap<String, Frame>,
}
impl Binding {
    pub fn bind(s: &Scene, p: &Plan) -> Result<Self> {
        let members = moving(s, &p.group)?;
        if members.contains(&p.fixed.part) {
            return Err("fixed reference belongs to moving group".into());
        }
        for path in std::iter::once(&p.site.part).chain(p.bearings.iter().map(|v| &v.part)) {
            find(s, path)?;
            if !members.contains(path) {
                return Err(format!("{path} is outside {}", p.group));
            }
        }
        let rest = s
            .parts()
            .iter()
            .map(|a| (a.path.clone(), part_frame(a)))
            .collect();
        Ok(Self {
            axis: Axis::from(s, &p.fixed)?,
            members,
            rest,
        })
    }
    pub fn check(&self, s: &Scene, p: &Plan, q: f64) -> Result<(Frame, f64, f64)> {
        if self.members != moving(s, &p.group)? || self.rest.len() != s.parts().len() {
            return Err("membership changed".into());
        }
        let mut peak = 0f64;
        for a in s.parts() {
            let rest = *self
                .rest
                .get(&a.path)
                .ok_or_else(|| format!("unexpected part {}", a.path))?;
            let expected = if self.members.contains(&a.path) {
                self.axis.transform(p.kind, q, rest)
            } else {
                rest
            };
            let pos = check_frame(a, expected)
                .map_err(|e| format!("{} at {q}{}: {e}", p.name, p.unit()))?;
            peak = peak.max(pos);
        }
        let (site, radial) = self.axis.site(s, p)?;
        Ok((site, peak, radial))
    }
}

pub(super) fn check_frame(a: &Instance, expected: Frame) -> Result<f64> {
    let actual = part_frame(a);
    let pos = norm(sub(actual.origin, expected.origin));
    let rot = (0..3)
        .map(|i| norm(sub(actual.axes[i], expected.axes[i])))
        .fold(0f64, f64::max);
    if !pos.is_finite()
        || !rot.is_finite()
        || pos > 1e-6
        || rot > 1e-9
        || expected.reflected != actual.reflected
    {
        return Err(format!(
            "frame mismatch on {} (origin {pos:.9} mm, basis {rot:.10})",
            a.path
        ));
    }
    Ok(pos)
}

impl Axis {
    pub(super) fn site(&self, s: &Scene, p: &Plan) -> Result<(Frame, f64)> {
        let mut radial = 0f64;
        for bearing in &p.bearings {
            let b = Axis::from(s, bearing)?;
            let axis_error = norm(cross(b.u, self.u));
            let offset = norm(cross(sub(b.o, self.o), self.u));
            if axis_error > 1e-9 || offset > 1e-6 {
                return Err(format!(
                    "{} is off the {} axis by {offset:.6} mm (axis error {axis_error:.8})",
                    bearing.part, p.fixed.part
                ));
            }
            radial = radial.max(offset);
        }
        let mut site = part_frame(find(s, &p.site.part)?);
        if site.reflected {
            return Err("reflected interaction frame".into());
        }
        site.origin = site.point(p.site.offset_mm);
        Ok((site, radial))
    }
}
