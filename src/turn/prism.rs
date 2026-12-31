//! Vertical prisms on turned or polygonal stock. Split at heights and planar crossings,
//! keep only interfaces between solid and air, then close exposed contours.
//! Both deliveries consume the same oriented lines and circular arcs.
mod arrange;
mod cap;
mod normals;
pub(crate) use cap::{refine_fan, space_cap, Fan, Seat, Spacing};
mod panel;
pub(crate) use arrange::{fit_roll, roll};
pub(crate) use panel::imprint;
pub use panel::{Dish, Form, Panel};
pub(crate) fn planar_end(
    m: &mut crate::mesh::Mesh,
    ring: impl IntoIterator<Item = u32>,
    up: bool,
) -> Result<()> {
    let start = m.faces.len();
    cap::triangulate(m, vec![ring.into_iter().collect()], up, [0, 1])?;
    cap::finish_cap(m, start, up, false);
    Ok(())
}
mod circles;
pub mod compose;
mod regions;
mod rim;
pub(crate) mod round;
use super::{
    cross, edges,
    radial::{key, KEY_SCALE},
    sub, unit, Band, Length, Result,
};
use crate::design::Point;
use round::Round;
use std::{
    collections::{BTreeMap, BTreeSet},
    f64::consts::TAU,
};

pub(crate) const CORNERS: [&str; 4] = ["backRight", "backLeft", "frontLeft", "frontRight"];
pub const MAX_TOOLS: usize = 16;
/// A single layer of mutually separate through-holes has no tool crossings.
pub const MAX_BORES: usize = 64;
pub const MAX_CORNERS: usize = 128;
// One base outline. Keep the lower per-tool and aggregate limits for cutters.
pub(crate) const MAX_STOCK: usize = 256;
// Keep the former worst case of one 12-sided outline per tool.
pub const TOOL_CORNERS: usize = 192;
const EPS: f64 = 1e-7;
type V = [f64; 2];
type Node = [i64; 3];
type Pair = (Node, Node, Node);
type Ring = Vec<Edge>;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Footprint {
    Polygon(Vec<[Length; 2]>),
    /// A radial tab with circular roots tangent to a turned outside wall.
    Web {
        end: [Length; 2],
        width: Length,
        radius: Length,
    },
    Disk {
        center: [Length; 2],
        diameter: Length,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Prism {
    pub add: bool,
    pub heights: [Length; 2],
    pub outline: Footprint,
}
pub(crate) fn tool_radius(tools: &BTreeMap<String, Prism>) -> f64 {
    tools
        .values()
        .map(|p| match p.outline {
            Footprint::Disk { diameter, .. } => diameter.mm() / 2.,
            Footprint::Polygon(_) => 0.,
            Footprint::Web { radius, .. } => radius.mm(),
        })
        .fold(0., f64::max)
}

/// Material before any named joins and cuts. A hollow is part of the
/// stock, so a later join can add a rib inside it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Blank {
    Filleted {
        size: [Length; 3],
        radii: BTreeMap<String, Length>,
    },
    Rounded {
        size: [Length; 3],
        radius: Length,
    },
    Box {
        size: [Length; 3],
        bevel: Length,
        hollow: Option<[Length; 2]>,
    },
    RoundedPolygon {
        heights: [Length; 2],
        outline: Vec<[Length; 2]>,
        radius: Length,
    },
    Polygon {
        heights: [Length; 2],
        outline: Vec<[Length; 2]>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Extruded {
    stock: Blank,
    pub(crate) boundary: Boundary,
}
impl Extruded {
    pub(crate) fn resolve(stock: &Blank, tools: &BTreeMap<String, Prism>) -> Result<Self> {
        Ok(Self {
            boundary: Boundary::build(&[], Some(stock), tools)?,
            stock: stock.clone(),
        })
    }
    pub fn stock(&self) -> &Blank {
        &self.stock
    }
    pub fn prisms(&self) -> &BTreeMap<String, Prism> {
        &self.boundary.tools
    }
    pub(crate) fn arc_radius(&self) -> f64 {
        self.boundary
            .scales
            .iter()
            .map(|&(_, r, _)| r)
            .fold(0., f64::max)
    }
    pub(crate) fn extent(&self) -> f64 {
        if let Blank::Rounded { size, .. } = self.stock {
            return size[0].mm() / 2.;
        }
        self.boundary.extent()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Edge {
    pub a: Point,
    pub b: Point,
    /// Signed angle around Z, zero for a segment.
    pub angle: f64,
    pub center: V,
}
fn xy([x, y, _]: Point) -> V {
    [x, y]
}
fn lift([x, y]: V, z: f64) -> Point {
    [x, y, z]
}
fn norm([x, y]: V) -> f64 {
    x.hypot(y)
}
fn dot([x, y]: V, [u, v]: V) -> f64 {
    x * u + y * v
}
impl Edge {
    fn line(a: Point, b: Point) -> Self {
        Self {
            a,
            b,
            angle: 0.,
            center: [0.; 2],
        }
    }
    fn rev(self) -> Self {
        Self {
            a: self.b,
            b: self.a,
            angle: -self.angle,
            center: self.center,
        }
    }
    fn pair(self) -> Pair {
        (
            key(self.a),
            key(self.b),
            if self.angle == 0. {
                [0; 3]
            } else {
                key(self.at(0.5))
            },
        )
    }
    pub fn at(self, t: f64) -> Point {
        if self.angle < 0. {
            return self.rev().at(1. - t);
        }
        if t == 0. {
            return self.a;
        }
        if t == 1. {
            return self.b;
        }
        if self.angle == 0. {
            return std::array::from_fn(|k| self.a[k] + t * (self.b[k] - self.a[k]));
        }
        let [x, y] = sub(xy(self.a), self.center);
        let (s, c) = (self.angle * t).sin_cos();
        [
            self.center[0] + (x * c - y * s),
            self.center[1] + (x * s + y * c),
            self.a[2],
        ]
    }
    fn sample(self, i: usize, n: usize) -> Point {
        if self.angle < 0. {
            self.rev().at((n - i) as f64 / n as f64)
        } else {
            self.at(i as f64 / n as f64)
        }
    }
    fn steps(self, n: usize) -> usize {
        ((self.angle.abs() * n as f64 / TAU - 1e-10).ceil() as usize).max(1)
    }
    fn area(self) -> f64 {
        let a = xy(self.a);
        if self.angle == 0. {
            cross(a, xy(self.b))
        } else {
            let v = sub(a, self.center);
            self.angle * dot(v, v) + cross(self.center, sub(xy(self.b), a))
        }
    }
    // Midpoint displaced to the left or right in the horizontal plane.
    fn probe(self, side: f64) -> V {
        let p = xy(self.at(0.5));
        let [x, y] = unit(sub(xy(self.b), xy(self.a)));
        [p[0] - y * side, p[1] + x * side]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Face {
    pub cap: Option<bool>,
    pub bend: Option<Box<Band>>,
    pub rings: Vec<Ring>,
}

#[derive(Default, Clone, Debug, PartialEq)]
pub(crate) struct Boundary {
    pub rounding: Option<Round>,
    pub tools: BTreeMap<String, Prism>,
    pub faces: Vec<Face>,
    pub volume: f64,
    scales: Vec<(V, f64, bool)>,
}

impl Face {
    pub fn upper(&self) -> usize {
        self.rings[0]
            .iter()
            .rposition(|e| e.a[2] == e.b[2])
            .unwrap()
    }
}
impl Boundary {
    fn extent(&self) -> f64 {
        self.faces
            .iter()
            .flat_map(|f| f.rings.iter().flatten())
            .map(|e| e.a[0].abs())
            .fold(0., f64::max)
    }
    pub(crate) fn z_range(&self) -> (f64, f64) {
        self.faces
            .iter()
            .flat_map(|f| f.rings.iter().flatten())
            .map(|edge| edge.a[2])
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), z| {
                (lo.min(z), hi.max(z))
            })
    }
    pub(super) fn build(
        bands: &[Band],
        stock: Option<&Blank>,
        tools: &BTreeMap<String, Prism>,
    ) -> Result<Self> {
        if tools.len() > MAX_BORES {
            return Err(format!(
                "at most {MAX_BORES} through-holes per part or {MAX_TOOLS} general prisms"
            ));
        }
        let rounding = match stock {
            Some(Blank::Rounded { size, radius }) => Some(Round::new(*size, *radius, tools)?),
            _ => None,
        };
        let mut body = Self {
            rounding,
            tools: tools.clone(),
            faces: vec![],
            volume: 0.,
            scales: vec![],
        };
        arrange::construct(&mut body, bands, stock)?;
        body.check()?;
        if let Some(round) = rounding {
            body.volume += round.extra();
        }
        Ok(body)
    }
    fn wall(&mut self, levels: &[Edge], ends: &BTreeSet<Node>, bend: Option<Band>) {
        let low = levels[0];
        let high = *levels.last().unwrap();
        let area = if low.angle == 0. || low.center != [0.; 2] {
            low.area()
        } else {
            let (a, b) = (norm(xy(low.a)), norm(xy(high.a)));
            low.angle * (a * a + a * b + b * b) / 3.
        };
        self.volume += bend.map_or_else(
            || 0.5 * (high.a[2] - low.a[2]) * area,
            |b| b.volume() * low.angle.abs() / TAU,
        );
        let mut ring = vec![low];
        let mut p = low.b;
        for q in levels
            .iter()
            .skip(1)
            .map(|e| e.b)
            .filter(|q| ends.contains(&key(*q)))
        {
            ring.push(Edge::line(p, q));
            p = q;
        }
        ring.push(high.rev());
        p = high.a;
        for q in levels
            .iter()
            .rev()
            .skip(1)
            .map(|e| e.a)
            .filter(|q| ends.contains(&key(*q)))
        {
            ring.push(Edge::line(p, q));
            p = q;
        }
        self.faces.push(Face {
            bend: bend.map(Box::new),
            cap: None,
            rings: vec![ring],
        });
    }
    // Across any edge exactly two faces must meet in opposite directions.
    // Walk the adjacency graph to reject loose tools and severed parts.
    fn check(&self) -> Result<()> {
        check_shell(
            self.volume,
            self.faces.iter().map(|f| (crate::frame::IDENTITY, f)),
        )
    }
}
fn check_shell<'a>(
    volume: f64,
    patches: impl Iterator<Item = (crate::frame::Frame, &'a Face)>,
) -> Result<()> {
    check_wires(
        volume,
        patches.map(|(frame, f)| {
            let pair = move |e: Edge| {
                (
                    key(frame.point(e.a)),
                    key(frame.point(e.b)),
                    if e.angle == 0. {
                        [0; 3]
                    } else {
                        key(frame.point(e.at(0.5)))
                    },
                )
            };
            f.rings
                .iter()
                .map(move |r| r.iter().copied().map(pair).collect::<Vec<_>>())
        }),
    )
}

fn check_wires(
    volume: f64,
    patches: impl Iterator<Item = impl IntoIterator<Item = Vec<Pair>>>,
) -> Result<()> {
    let mut faces = vec![];
    let mut incidence = BTreeMap::new();
    for (id, rings) in patches.enumerate() {
        faces.push(Vec::new());
        for r in rings {
            for (&k, &(a, b, m)) in r.iter().zip(r.iter().cycle().skip(1)) {
                if k.1 != a || k.0 == k.1 || incidence.insert(k, (id, (b, a, m))).is_some() {
                    return Err("ambiguous or collapsed prism contact".into());
                }
            }
        }
    }
    for (&(a, b, m), &(id, _)) in &incidence {
        let j = incidence.get(&(b, a, m)).ok_or("open prism boundary")?;
        faces[id].push(j.0);
    }
    // The faces around a vertex must form one fan, even when
    // two solids touching at that point connect elsewhere.
    let mut vertices = BTreeSet::new();
    while let Some(&start) = incidence.keys().next() {
        if !vertices.insert(start.1) {
            return Err("ambiguous point contact between prism faces".into());
        }
        let mut at = start;
        loop {
            at = incidence.remove(&at).ok_or("open prism fan")?.1;
            if at == start {
                break;
            }
        }
    }
    if faces.is_empty() || volume <= 0. {
        return Err("empty prism result".into());
    }
    let mut seen = BTreeSet::new();
    let mut stack = vec![0];
    while let Some(id) = stack.pop() {
        if seen.insert(id) {
            stack.extend(&faces[id]);
        }
    }
    if seen.len() != faces.len() {
        return Err("a prism must leave one connected shell".into());
    }
    Ok(())
}
