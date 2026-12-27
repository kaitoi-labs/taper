//! Local millimetre frames. Basis vectors are columns. Reflection is local X.
use crate::{
    design::{valid_name, Design, Group, Operation, Point},
    eval::Scene,
    Result,
};
use std::collections::{BTreeMap, BTreeSet};
mod anchor;
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub axes: [Point; 3],
    pub origin: Point,
    pub reflected: bool,
}
pub const IDENTITY: Frame = Frame {
    axes: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
    origin: [0.; 3],
    reflected: false,
};
impl Frame {
    fn new(g: &Group) -> Result<Self> {
        let mut f = Self::local(g.degrees, g.millidegrees, g.at.map(|v| v.mm()), g.mirror)?;
        // Move to the pivot, apply the linear part, then return to the rest frame.
        if g.pivot != [Default::default(); 3] {
            let p = g.pivot.map(|v| v.mm());
            let moved = f.vector(p);
            for i in 0..3 {
                f.origin[i] += p[i] - moved[i];
            }
        }
        Ok(f)
    }
    pub(crate) fn local(
        degrees: [i16; 3],
        remainder: [i16; 3],
        origin: Point,
        mirror: bool,
    ) -> Result<Self> {
        let mut angles = [0.; 3];
        for i in 0..3 {
            let n = i32::from(degrees[i]) * 1000 + i32::from(remainder[i]);
            if n.unsigned_abs() > 720000 || n / 1000 != i32::from(degrees[i]) {
                return Err("angle outside ±720deg or invalid millidegree remainder".into());
            }
            angles[i] = (f64::from(n) / 1000.).to_radians();
        }
        Ok(Self::radians(angles, origin, mirror))
    }
    pub(crate) fn radians(angles: Point, origin: Point, mirror: bool) -> Self {
        let [(a, b), (c, d), (e, f)] = angles.map(f64::sin_cos);
        let mut axes = [
            [f * d, e * d, -c],
            [f * c * a - e * b, e * c * a + f * b, d * a],
            [f * c * b + e * a, e * c * b - f * a, d * b],
        ];
        if mirror {
            axes[0] = axes[0].map(|v| -v)
        }
        Self {
            axes,
            origin,
            reflected: mirror,
        }
    }
    pub fn vector(&self, v: Point) -> Point {
        std::array::from_fn(|i| {
            v[0] * self.axes[0][i] + v[1] * self.axes[1][i] + v[2] * self.axes[2][i]
        })
    }
    pub fn point(&self, v: Point) -> Point {
        let r = self.vector(v);
        std::array::from_fn(|i| r[i] + self.origin[i])
    }
    pub fn then(&self, parent: &Self) -> Self {
        Self {
            origin: parent.point(self.origin),
            axes: self.axes.map(|v| parent.vector(v)),
            reflected: self.reflected ^ parent.reflected,
        }
    }
    pub fn gltf(&self) -> [f64; 16] {
        let [a, b, c] = self.axes;
        let [x, y, z] = self.origin;
        [
            a[0],
            a[2],
            -a[1],
            0.,
            c[0],
            c[2],
            -c[1],
            0.,
            -b[0],
            -b[2],
            b[1],
            0.,
            x / 1000.,
            z / 1000.,
            -y / 1000.,
            1.,
        ]
    }
}
#[derive(Clone, Debug)]
pub struct Node {
    pub name: String,
    pub parent: Option<usize>,
    pub local: Frame,
}

impl Node {
    // Only a generated placement has a qualified name. The collection is
    // the authored target for grouping. Each placement adds translation only.
    pub(crate) fn collection(&self) -> Option<&str> {
        self.name.split_once('.').map(|(name, _)| name)
    }
}

pub(crate) fn resolve(d: &Design, s: &mut Scene) -> Result<()> {
    let mut nodes = BTreeMap::new();
    let mut parents = BTreeMap::new();
    let mut lines = BTreeMap::new();
    let mut targets = BTreeSet::new();
    for f in &d.features {
        if let Operation::Group(g) = &f.op {
            if g.members.is_empty() || nodes.len() >= 256 {
                return Err(format!(
                    "line {} ({}): empty group or group budget exceeded",
                    f.line, f.name
                ));
            }
            nodes.insert(f.name.clone(), s.nodes.len());
            s.nodes.push(Node {
                name: f.name.clone(),
                parent: None,
                local: Frame::new(g).map_err(|e| format!("line {} ({}): {e}", f.line, f.name))?,
            });
            for m in &g.members {
                if !valid_name(m) || parents.insert(m.clone(), f.name.clone()).is_some() {
                    return Err(format!(
                        "line {} ({}): {m}: invalid or multiple group memberships",
                        f.line, f.name
                    ));
                }
                lines.insert(m, f);
            }
        }
        if let Operation::Part(part) = &f.op {
            if matches!(
                part.profile,
                crate::design::Profile::Rib(_) | crate::design::Profile::Groove(_)
            ) {
                // Surface details inherit the host frame.
                continue;
            }
        }
        if matches!(
            f.op,
            Operation::Group(_) | Operation::Part(_) | Operation::Instances(_)
        ) {
            targets.insert(f.name.clone());
        }
    }
    for key in parents.keys() {
        if !targets.contains(key) {
            let f = lines[key];
            return Err(format!(
                "line {} ({}): unknown group member {key}",
                f.line, f.name
            ));
        }
    }
    for n in &mut s.nodes {
        n.parent = parents
            .get(n.collection().unwrap_or(&n.name))
            .map(|k| nodes[k])
    }
    // Resolve in the host's parent space before traversing the graph.
    // Cycle detection below also covers indirect attachment cycles.
    for f in &d.features {
        if let Operation::Group(g) = &f.op {
            if let Some(a) = &g.anchor {
                let (host, frame) = anchor::locate(a, d, s)
                    .map_err(|e| format!("line {} ({}): {e}", f.line, f.name))?;
                let id = nodes[&f.name];
                if let Some((base, gap)) = a.member() {
                    if !g.members.contains(base) || s.nodes[id].local != IDENTITY {
                        return Err(format!("line {} ({}): seat needs a direct member and an untransformed attachment group", f.line, f.name));
                    }
                    anchor::seat(d, s, id, (a, frame), (base, gap))
                        .map_err(|e| format!("line {} ({}): {e}", f.line, f.name))?;
                }
                let node = &mut s.nodes[id];
                let parent = parents.get(host).map(|key| nodes[key]);
                if node.parent.is_some() && node.parent != parent {
                    return Err(format!(
                        "{} inherits the parent of {host}. Group the host alone",
                        f.name
                    ));
                }
                node.parent = parent;
                node.local = node.local.then(&frame);
            }
        }
    }
    let mut frames = vec![];
    for i in 0..s.nodes.len() {
        let mut owner = Some(i);
        let mut path = BTreeSet::new();
        let mut frame = IDENTITY;
        while let Some(j) = owner {
            if !path.insert(j) || path.len() > 32 {
                return Err(format!(
                    "{}: cyclic or too deep group hierarchy",
                    s.nodes[i].name
                ));
            }
            frame = frame.then(&s.nodes[j].local);
            owner = s.nodes[j].parent;
        }
        frames.push(frame);
    }
    for p in &mut s.instances {
        if let Some(id) = p.parent {
            p.frame = frames[id];
            continue;
        }
        let root = p.path.split('.').next().unwrap();
        let feature = if s.collections.contains_key(root) {
            root
        } else {
            p.path.rsplit('.').next().unwrap()
        };
        if let Some(owner) = parents.get(feature) {
            let id = nodes[owner];
            p.parent = Some(id);
            p.frame = frames[id];
        }
    }
    Ok(())
}
