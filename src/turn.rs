//! One oriented section in (radius, height). Resolve the boundary once,
//! before sampling a mesh or translating any surfaces to CAD.
mod pad;
pub(crate) mod prism;
pub use prism::compose::Composite;
pub use prism::{Blank, Dish, Extruded, Footprint, Form, Panel, Prism};
use std::collections::BTreeMap;
pub(crate) mod radial;
mod tube;
pub mod wall;
pub(crate) use pad::{Mount, Pad};
pub use radial::{Boss, Cut, Pattern, Relief};
pub(crate) use tube::Tube;
mod preview;
pub(crate) mod pull;
use crate::{design::Length, Result};
use std::f64::consts::PI;
pub const MAX_POINTS: usize = 64;
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Section {
    Path(Vec<[Length; 2]>),
    Pulled(Vec<[Length; 2]>, [i16; 2], [Length; 4]),
    Cylinder {
        diameter: Length,
        height: Length,
        hollow: Option<[Length; 2]>,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Join {
    Pad([Length; 5]),
    Arc([Length; 5]),
    Path(Box<[Length; 8]>, [Length; 3]),
}
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Revolve {
    pub section: Section,
    pub round: Length,
    pub join: Option<Join>,
    pub radial: Option<Box<Pattern>>,
    pub prisms: BTreeMap<String, Prism>,
}
pub(crate) type Rz = [f64; 2];
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Band {
    pub a: Rz,
    pub b: Rz,
    pub center: Option<Rz>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    pub(crate) bands: Vec<Band>,
    pub(crate) pull: Option<Box<pull::Pull>>,
    pub(crate) pad: Option<Box<Mount>>,
    joint: Option<Box<([usize; 2], Tube)>>,
    pub(crate) radial: Option<radial::Network>,
    pub(crate) boundary: Option<Box<prism::Boundary>>,
    radius: f64,
    volume: f64,
}
fn sub([r, z]: Rz, [s, w]: Rz) -> Rz {
    [r - s, z - w]
}
fn cross([r, z]: Rz, [s, w]: Rz) -> f64 {
    r * w - z * s
}
// Keep both tangent points exact. With k equal angles and interior
// radii scaled by s, the polygonal area in units of r²/2 is
// sin(t) * ((k-2)*s² + 2*s). Solve for the circular sector area.
fn sector_scale(steps: usize) -> f64 {
    let k = steps as f64;
    let a = (PI / 2.) / (PI / (2. * k)).sin();
    a / (1. + (1. + (k - 2.) * a).sqrt())
}

fn unit([x, y]: Rz) -> Rz {
    let h = x.hypot(y);
    [x / h, y / h]
}
fn edges(path: &[Rz]) -> impl Iterator<Item = (Rz, Rz)> + '_ {
    path.iter()
        .copied()
        .zip(path.iter().copied().cycle().skip(1))
}
impl Section {
    fn points(&self) -> Result<Vec<Rz>> {
        match self {
            Self::Cylinder {
                diameter,
                height,
                hollow,
            } => {
                let r = diameter.positive("diameter")?.mm() / 2.;
                let z = height.positive("height")?.mm();
                let mut p = vec![[0., 0.], [r, 0.], [r, z]];
                if let Some([wall, base]) = hollow {
                    let w = r - wall.positive("wall")?.mm();
                    let b = base.positive("base")?.mm();
                    if w < 0.001 || z - b < 0.001 {
                        return Err(format!("hollow requires wall below {r} mm and base below {z} mm with 0.001 mm clearance"));
                    }
                    p.extend([[w, z], [w, b], [0., b]]);
                } else {
                    p.push([0., z])
                }
                Ok(p)
            }
            Self::Path(p) | Self::Pulled(p, ..) => {
                if !(3..=MAX_POINTS).contains(&p.len()) {
                    return Err(format!("revolve expects 3 to {MAX_POINTS} points"));
                }
                Ok(p.iter().map(|q| q.map(Length::mm)).collect())
            }
        }
    }
}
// A redundant station is neither a corner nor a new edge. Use exact
// authored nanometres, so a small intentional bend never disappears.
// Only retry a rejected profile. Keep the original diagnostics on failure.
fn corners(points: &[[Length; 2]]) -> Option<Vec<Rz>> {
    let n = points.len();
    let mut out = Vec::with_capacity(n);
    for (i, p) in points.iter().enumerate() {
        let delta =
            |a: &[Length; 2], b: &[Length; 2]| [0, 1].map(|j| i128::from(b[j].nm() - a[j].nm()));
        let [x, y] = delta(&points[(i + n - 1) % n], p);
        let [u, v] = delta(p, &points[(i + 1) % n]);
        if x * v == y * u && x * u + y * v > 0 && (x * x + y * y).min(u * u + v * v) >= 1_000_000 {
            continue;
        }
        out.push(p.map(Length::mm));
    }
    (out.len() >= 3 && out.len() < n).then_some(out)
}

fn validate(p: &[Rz], round: f64) -> Result<()> {
    let mut issues = Vec::new();
    if !p.iter().any(|q| q[1] == 0.) {
        let z = p.iter().map(|q| q[1]).fold(f64::INFINITY, f64::min);
        issues.push(format!("start the bottom at 0 mm. Subtract {z} mm from every height and add {z} mm to the placement along the local axis"));
    }
    let poles = p.iter().filter(|q| q[0] == 0.).count();
    if poles != 0 && (poles != 2 || !edges(p).any(|(a, b)| a[0] == 0. && b[0] == 0.)) {
        issues.push("axis contact must be a single segment".to_string());
    }
    for (i, (a, b)) in edges(p).enumerate() {
        let j = (i + 1) % p.len();
        let d = sub(b, a);
        if a[0] < 0. || a[1] < 0. {
            issues.push(format!(
                "point {} needs nonnegative radius and height",
                i + 1
            ));
        }
        if (a[0] == 0.) != (b[0] == 0.) && d[1] != 0. {
            issues.push(format!("revolve requires a flat cap where the section meets the axis at points {} and {}. Match their heights",i+1,j+1));
        }
        let next = sub(p[(j + 1) % p.len()], b);
        if d[0].hypot(d[1]) < 0.001 {
            issues.push(format!("edge {} is shorter than 0.001 mm", i + 1));
        } else if next[0].hypot(next[1]) >= 0.001 && cross(unit(d), unit(next)).abs() < 1e-7 {
            issues.push(format!(
                "point {} ({},{} mm) is collinear with its neighbors",
                j + 1,
                b[0],
                b[1]
            ));
        }
    }
    if !issues.is_empty() {
        return Err(format!(
            "revolve profile (1-based, including axis caps): {}",
            issues.join(". ")
        ));
    }
    for i in 0..p.len() {
        check_crossings(p, i, round)?;
    }
    if edges(p).map(|(a, b)| cross(a, b)).sum::<f64>() <= 0. {
        return Err("use counterclockwise (radius, height) points".into());
    }
    Ok(())
}

// The same non-adjacent edge test applies to radius-height and XY profiles.
fn check_crossings(p: &[[f64; 2]], i: usize, round: f64) -> Result<()> {
    let (a, b) = (p[i], p[(i + 1) % p.len()]);
    for (j, (c, e)) in edges(p).enumerate().skip(i + 2) {
        if i == 0 && j == p.len() - 1 {
            continue;
        }
        // A quarter-circle stays within its corner square. Keep
        // non-neighboring edges far enough apart for both rounds.
        // The axis is a closure in the section, never a rounded edge.
        if round > 0. {
            let axis = (a[0] == 0. && b[0] == 0.) || (c[0] == 0. && e[0] == 0.);
            let limit = (0..2)
                .map(|k| a[k].min(b[k]).max(c[k].min(e[k])) - a[k].max(b[k]).min(c[k].max(e[k])))
                .fold(0., f64::max)
                / if axis { 1. } else { 2. };
            if limit <= round + 5e-8 {
                let hint = if limit > 0. {
                    format!("Use a radius below {limit} mm or increase the gap")
                } else {
                    "Separate the profile edges before rounding".into()
                };
                return Err(format!(
                    "round {round} mm has insufficient clearance between edges {} and {}. {hint}",
                    i + 1,
                    j + 1
                ));
            }
        }
        let same_side = |x, y, u, v| {
            let n = unit(sub(y, x));
            let f = |q| cross(n, sub(q, x));
            f(u).min(f(v)) > 1e-7 || f(u).max(f(v)) < -1e-7
        };
        let apart = (0..2).any(|k| {
            a[k].min(b[k]) > c[k].max(e[k]) + 1e-7 || c[k].min(e[k]) > a[k].max(b[k]) + 1e-7
        });
        if !apart && !same_side(a, b, c, e) && !same_side(c, e, a, b) {
            return Err(format!(
                "profile edges {} and {} intersect or touch",
                i + 1,
                j + 1
            ));
        }
    }
    Ok(())
}
impl Revolve {
    pub fn resolve(&self) -> Result<Body> {
        let mut p = self.section.points()?;
        if let Err(error) = validate(&p, self.round.mm()) {
            let (Section::Path(points) | Section::Pulled(points, ..)) = &self.section else {
                return Err(error);
            };
            p = corners(points)
                .filter(|q| validate(q, self.round.mm()).is_ok())
                .ok_or(error)?;
        }
        // Begin at the outgoing pole so the degenerate axis edge is last.
        let first = edges(&p).position(|(a, b)| a[0] == 0. && b[0] > 0.);
        if let Some(i) = first {
            p.rotate_left(i)
        }
        let r = self.round.mm();
        if r != 0. {
            self.round.positive("round")?;
        }
        let radius = p.iter().map(|q| q[0]).fold(0., f64::max);
        let mut bands = Vec::new();
        let inset = |[x, _]: Rz| if x == 0. { 0. } else { r };
        for (i, (a, b)) in edges(&p).enumerate() {
            let d = sub(b, a);
            let u = unit(d);
            if r > 0. && d[0] != 0. && d[1] != 0. {
                return Err("round requires an orthogonal section".into());
            }
            if d[0].hypot(d[1]) <= inset(a) + inset(b) + 1e-7 {
                let limit = d[0].hypot(d[1]) / if a[0] != 0. && b[0] != 0. { 2. } else { 1. };
                return Err(format!("round {r} mm consumes profile edge {}. Use a radius below {limit} mm on this edge", i + 1));
            }
            let shift = |q: Rz, t: f64| [q[0] + t * u[0], q[1] + t * u[1]];
            let start = shift(a, inset(a));
            let end = shift(b, -inset(b));
            if a[0] != 0. || b[0] != 0. {
                bands.push(Band {
                    a: start,
                    b: end,
                    center: None,
                });
            }
            if inset(b) > 0. {
                let v = unit(sub(p[(i + 2) % p.len()], b));
                let step = v.map(|x| -r * x);
                let center = sub(end, step);
                let after = sub(b, step);
                // Radius is monotone on this quarter arc. The unused
                // portion of the supporting circle may cross the axis.
                if end[0].min(after[0]) <= 1e-7 {
                    return Err("round would reach the axis".into());
                }
                bands.push(Band {
                    a: end,
                    b: after,
                    center: Some(center),
                });
            }
        }
        let boundary = if self.prisms.is_empty() {
            None
        } else {
            if self.join.is_some() || self.radial.is_some() {
                return Err(
                    "combine axial prisms with turned stock before attachments or radial cuts"
                        .into(),
                );
            }
            Some(Box::new(prism::Boundary::build(
                &bands,
                None,
                &self.prisms,
            )?))
        };
        let (joint, pad) = match &self.join {
            Some(Join::Arc(args)) => (Some(Tube::attach(*args, radius, &bands)?), None),
            Some(Join::Pad(args)) => (
                None,
                Some(Mount::attach(*args, &bands, self.radial.as_deref())?),
            ),
            Some(Join::Path(points, d)) => (Some(Tube::path(**points, *d, radius, &bands)?), None),
            None => (None, None),
        };
        if joint.is_some() && self.radial.is_some() {
            return Err("use one attachment family per turned body".into());
        }
        let mut volume = bands.iter().map(Band::volume).sum::<f64>();
        if let Some(p) = &pad {
            volume += p.volume(&bands)
        }
        if let Some((_, arc)) = joint {
            volume += arc.volume()
        }
        let radial = self
            .radial
            .as_deref()
            .filter(|_| pad.is_none())
            .cloned()
            .map(|p| p.resolve(&bands, &mut volume))
            .transpose()?;
        let radius = radial.as_ref().map_or(radius, |n| n.outer_radius(radius));
        if let Some(b) = &boundary {
            volume = b.volume;
        }
        let mut body = Body {
            pull: None,
            boundary,
            radial,
            bands,
            joint: joint.map(Box::new),
            pad,
            radius,
            volume,
        };
        if let Section::Pulled(_, angles, distances) = self.section {
            body.deform(angles, distances)?;
        }
        Ok(body)
    }
}
impl Body {
    pub(crate) fn untrimmed(&self) -> bool {
        self.pull.is_none()
            && self.joint.is_none()
            && self.pad.is_none()
            && self.radial.is_none()
            && self.boundary.is_none()
    }
    pub(crate) fn plain_section(&self) -> Result<()> {
        if !self.untrimmed() || self.bands.iter().any(|e| e.center.is_some()) {
            return Err("measurement requires an unmodified straight-sided section".into());
        }
        Ok(())
    }
    pub(crate) fn joint(&self) -> Option<([usize; 2], Tube)> {
        self.joint.as_deref().copied()
    }
    pub fn volume(&self) -> f64 {
        self.volume
    }
    pub fn radius(&self) -> f64 {
        self.radius
    }
    pub fn profile(&self) -> impl Iterator<Item = (Rz, Rz, Option<Rz>)> + '_ {
        self.bands.iter().map(|e| (e.a, e.b, e.center))
    }
    pub fn pad(&self) -> Option<[f64; 5]> {
        let p = self.pad.as_ref()?.pad;
        Some([p.x, p.low, p.high, p.r * 2., p.bore * 2.])
    }
    pub fn attachment(&self) -> Option<[f64; 5]> {
        self.joint()
            .filter(|(_, t)| t.curve.is_none())
            .map(|(_, a)| a.dimensions())
    }
    pub fn path(&self) -> Option<([Rz; 4], [f64; 3])> {
        let t = self.joint()?.1;
        let c = t.curve?;
        Some((c.p, [t.r * 2., c.start * 2., c.end * 2.]))
    }
    pub fn prisms(&self) -> Option<&BTreeMap<String, Prism>> {
        self.boundary.as_ref().map(|b| &b.tools)
    }
    pub fn pattern(&self) -> Option<&Pattern> {
        self.radial
            .as_ref()
            .map(|n| &n.pattern)
            .or_else(|| self.pad.as_ref()?.drill.as_ref().map(|(_, p)| p))
    }
    pub(crate) fn extent(&self) -> f64 {
        if let Some(body) = &self.boundary {
            return body
                .faces
                .iter()
                .flat_map(|f| f.rings.iter().flatten())
                .map(|e| e.a[0].hypot(e.a[1]))
                .fold(self.radius, f64::max);
        }
        if let Some(Boss {
            diameter: d,
            end,
            tilt,
            ..
        }) = self.pattern().and_then(|p| p.join)
        {
            let lip = end.mm() + f64::from(tilt).to_radians().sin().abs() * d.mm() / 2.;
            return self.radius.max(lip.hypot(d.mm() / 2.));
        }
        if let Some(m) = &self.pad {
            return self.radius.max(m.pad.x + m.pad.r);
        }
        self.joint().map_or(self.radius, |(_, a)| a.x + a.rx + a.r)
    }
}
impl Band {
    pub fn at(&self, t: f64) -> Rz {
        if let Some(c) = self.center {
            let (s, k) = (t * PI / 2.).sin_cos();
            std::array::from_fn(|i| c[i] + (self.a[i] - c[i]) * k + (self.b[i] - c[i]) * s)
        } else {
            std::array::from_fn(|i| self.a[i] + (self.b[i] - self.a[i]) * t)
        }
    }
    // Integrate pi radius^2 dz. Only a rounded corner needs quadrature.
    fn volume(&self) -> f64 {
        let [x, z] = self.a;
        let [y, w] = self.b;
        PI * if let Some([_, v]) = self.center {
            integrate(0., PI / 2., |q| {
                self.at(q * 2. / PI)[0].powi(2) * ((w - v) * q.cos() - (z - v) * q.sin())
            })
        } else {
            (w - z) * (x * x + x * y + y * y) / 3.
        }
    }
}
// Eight point Gauss-Legendre integration on a smooth interval.
pub(crate) fn integrate(a: f64, b: f64, f: impl Fn(f64) -> f64) -> f64 {
    let half = (b - a) * 0.5;
    let mid = (a + b) * 0.5;
    half * [
        (0.1834346424956498, 0.362683783378362),
        (0.525532409916329, 0.3137066458778873),
        (0.7966664774136267, 0.2223810344533745),
        (0.9602898564975363, 0.1012285362903763),
    ]
    .into_iter()
    .map(|(u, w)| w * (f(mid - half * u) + f(mid + half * u)))
    .sum::<f64>()
}
