//! A section with a stable width reference, centered at its area centroid.
//! Both mesh and CAD evaluate this same moving coordinate system.
use super::{
    rail::{cubic, validate},
    *,
};
use crate::{
    design::checked_degrees,
    mesh::{cross, dot, sub},
};
mod crown;
pub(crate) mod groove;
use crown::Crown;
mod loft;
pub(crate) mod pocket;
pub(crate) mod rib;
mod sections;
mod separation;
mod trim;
pub(crate) use sections::{rolled, sections};
mod sample;
mod spline;
pub(crate) use loft::loft;
pub(super) use sample::warp;
pub(crate) use spline::spline;
pub(crate) const MAX_CORNERS: usize = 128;
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    Guided(Plan),
    Levels(Vec<Point>),
    Sections(Vec<Vec<Point>>),
}
type Pair = [f64; 2];
pub(crate) type Frame = [Point; 3];
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Section {
    Oval([Length; 2]),
    Rectangle([Length; 2]),
    Outline(Vec<[Length; 2]>),
}
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Plan {
    pub poles: Vec<[Length; 3]>,
    pub section: Section,
    pub tip: Option<[Length; 2]>,
    pub guide: String,
    pub roll: i16,
    pub twist: i16,
    pub core: Option<u8>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    // None for ordinary sections. Uniform periodic splines need no stored widths.
    spline: Option<Box<[u16]>>,
    pub(crate) rolled: bool,
    planar_caps: bool,
    pub(crate) pockets: Box<[pocket::Pocket]>,
    grid: Option<Box<trim::Grid>>,
    pub(crate) crown: Option<Crown>,
    curves: Vec<loft::Cubic>,
    centers: Vec<Pair>,
    source: Source,
    guide: Point,
    sizes: [Pair; 2],
    // An empty corner list denotes a curved section.
    pub(crate) corners: Vec<Pair>,
    wall_gap: f64,
    pub(crate) core: f64,
    pub(crate) volume: f64,
    pub(crate) extent: f64,
}
fn norm(v: Point) -> f64 {
    dot(v, v).sqrt()
}
fn unit(v: Point) -> Point {
    let d = norm(v);
    v.map(|x| x / d)
}
fn det(a: Pair, b: Pair) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn dimensions(v: [Length; 2]) -> Result<Pair> {
    for d in v {
        d.positive("section span")?;
    }
    Ok(v.map(Length::mm))
}
fn polygon(points: &[[Length; 2]]) -> Result<(Pair, Vec<Pair>, f64, Pair)> {
    measure(points.iter().map(|q| q.map(Length::mm)).collect(), true)
}
fn measure(mut p: Vec<Pair>, fan: bool) -> Result<(Pair, Vec<Pair>, f64, Pair)> {
    let max = if fan {
        MAX_CORNERS
    } else {
        crate::turn::prism::MAX_STOCK
    };
    if !(3..=max).contains(&p.len()) {
        return Err(format!("outline needs 3 to {max} vertices"));
    }
    let mut area = 0.;
    let mut sum = [0.; 2];
    let (mut lo, mut hi) = (p[0], p[0]);
    for (&a, &b) in p.iter().zip(p.iter().cycle().skip(1)) {
        let w = det(a, b);
        area += w;
        for i in 0..2 {
            lo[i] = lo[i].min(a[i]);
            hi[i] = hi[i].max(a[i]);
            sum[i] += (a[i] + b[i]) * w;
        }
    }
    if area <= 1e-10 {
        return Err("outline must enclose positive area in counterclockwise order".into());
    }
    let size = std::array::from_fn(|i| hi[i] - lo[i]);
    for a in &mut p {
        for i in 0..2 {
            a[i] = (a[i] - sum[i] / (3. * area)) * 2. / size[i]
        }
    }
    if fan {
        // Positive sectors and exactly one revolution give a disjoint triangle
        // fan. Also reject paths that wind around the centroid more than once.
        let mut angle = 0.;
        for (&a, &b) in p.iter().zip(p.iter().cycle().skip(1)) {
            let w = det(a, b);
            if w <= 1e-10 {
                return Err("every outline edge must face the centroid".into());
            }
            angle += w.atan2(a[0] * b[0] + a[1] * b[1]);
        }
        if (angle - TAU).abs() > 1e-8 {
            return Err("outline winds more than once".into());
        }
    }
    Ok((
        size,
        p,
        0.5 * area / (size[0] * size[1]),
        sum.map(|x| x / (3. * area)),
    ))
}
fn path(plan: &Plan, t: f64) -> (Point, Point, Point) {
    let i = (t as usize).min((plan.poles.len() - 1) / 3 - 1);
    cubic(&plan.poles[3 * i..], t - i as f64)
}
impl Plan {
    pub(crate) fn resolve(&self) -> Result<Route> {
        checked_degrees(self.roll)?;
        checked_degrees(self.twist)?;
        let guide = match self.guide.as_str() {
            "x" => [1., 0., 0.],
            "y" => [0., 1., 0.],
            "z" => [0., 0., 1.],
            _ => return Err("guide must be x, y or z".into()),
        };
        let (start, corners, area) = match &self.section {
            Section::Oval(v) => (dimensions(*v)?, vec![], PI / 4.),
            Section::Rectangle(v) => (
                dimensions(*v)?,
                vec![[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]],
                1.,
            ),
            Section::Outline(p) => {
                let (size, ring, area, _) = polygon(p)?;
                (size, ring, area)
            }
        };
        let end = self.tip.map(dimensions).transpose()?.unwrap_or(start);
        let core = match self.core {
            None => 0.,
            Some(n @ 1..=99) => f64::from(n) / 100.,
            _ => return Err("core percentage must be 1 to 99".into()),
        };
        let sizes = [start, end];
        let mut radius = 0_f64;
        for [w, h] in sizes {
            if corners.is_empty() {
                radius = radius.max(w.max(h) / 2.)
            }
            for &[x, y] in &corners {
                radius = radius.max((x * w).hypot(y * h) / 2.)
            }
        }
        // For a planar path with width perpendicular to its plane, project
        // onto that plane. Width cannot bring the two bends into contact.
        let planar = self.roll == 0
            && self.twist == 0
            && self
                .poles
                .windows(2)
                .all(|p| (0..3).all(|i| guide[i] == 0. || p[0][i] == p[1][i]));
        let reach = if planar {
            let y = corners.iter().map(|q| q[1].abs()).fold(1., f64::max);
            y * start[1].max(end[1]) / 2.
        } else {
            radius
        };
        // Bound both endpoints. Width and height vary linearly.
        let limits = sizes.map(|size| {
            std::array::from_fn(|i| {
                if self.roll != 0 || self.twist != 0 {
                    return radius;
                }
                let mag = corners.iter().map(|c| c[i].abs()).fold(1., f64::max);
                mag * size[i] / 2.
            })
        });
        validate(&self.poles, reach, Some((guide, limits)))?;
        let extent = radius
            + self
                .poles
                .iter()
                .map(|p| p[0].mm().abs())
                .fold(0., f64::max);
        let mut r = Route {
            spline: None,
            rolled: false,
            planar_caps: false,
            grid: None,
            pockets: Box::default(),
            crown: None,
            curves: vec![],
            centers: vec![],
            source: Source::Guided(self.clone()),
            guide,
            sizes,
            corners,
            core,
            wall_gap: 0.,
            volume: 0.,
            extent,
        };
        // The first area moments vanish at the centroid. Integrate section
        // area times centerline speed independently of the preview triangles.
        let integrand = |t: f64| {
            let [w, h] = r.size(t);
            w * h * norm(path(self, t).1)
        };
        let n = r.spans() * 64;
        let sum = (0..=n)
            .map(|i| {
                integrand(i as f64 / 64.)
                    * if i == 0 || i == n {
                        1.
                    } else if i % 2 == 0 {
                        2.
                    } else {
                        4.
                    }
            })
            .sum::<f64>();
        r.volume = area * (1. - core * core) * sum / 192.;
        Ok(r)
    }
}
impl Route {
    pub fn crown(&self) -> Option<[u8; 2]> {
        self.crown.map(|c| c.reach)
    }
    pub fn outline(&self) -> &[[f64; 2]] {
        &self.corners
    }
    pub fn source(&self) -> &Source {
        &self.source
    }
    /// Radius of the two end rolls on an extruded outline.
    pub fn rim_radius_mm(&self) -> Option<f64> {
        match &self.source {
            Source::Sections(rings) if self.rolled => {
                Some(rings[rings.len() / 2 - 1][0][2] - rings[0][0][2])
            }
            _ => None,
        }
    }
    pub fn centers(&self) -> &[Pair] {
        &self.centers
    }
    pub fn sizes(&self) -> [Pair; 2] {
        self.sizes
    }
    pub fn is_fair(&self) -> bool {
        !self.curves.is_empty()
    }
    /// When the inside wall descends to the first station, join both
    /// endpoints in one annulus. A guided path can also end at the same
    /// height but still needs separate caps.
    pub(crate) fn open_foot(&self) -> bool {
        match &self.source {
            Source::Levels(rows) => rows[0][2] == rows[self.spans()][2],
            Source::Sections(rows) => rows[0][0][2] == rows[self.spans()][0][2],
            Source::Guided(_) => false,
        }
    }
    pub(crate) fn spans(&self) -> usize {
        match &self.source {
            Source::Guided(p) => (p.poles.len() - 1) / 3,
            Source::Levels(l) => l.len() - 1,
            Source::Sections(l) => l.len() - 1,
        }
    }
    fn size(&self, t: f64) -> Pair {
        let [a, b] = self.sizes;
        std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t / self.spans() as f64)
    }
    pub(crate) fn frame(&self, t: f64) -> Frame {
        let plan = match &self.source {
            Source::Sections(rows) => {
                let i = (t as usize).min(rows.len() - 2);
                let center = |j: usize| {
                    self.centers[i][j]
                        + (self.centers[i + 1][j] - self.centers[i][j]) * (t - i as f64)
                };
                return [
                    [center(0), center(1), sections::station(rows, t, 0)[2]],
                    [1., 0., 0.],
                    [0., 1., 0.],
                ];
            }
            Source::Levels(levels) => {
                let i = (t as usize).min(levels.len() - 2);
                let a = levels[i];
                let b = levels[i + 1];
                if let Some(curve) = self.curves.get(i) {
                    let u = t - i as f64;
                    let [w, h, x, y] = curve.at(u);
                    return [
                        [x, y, a[2] + (b[2] - a[2]) * curve.1.height(u).0],
                        [w / 2., 0., 0.],
                        [0., h / 2., 0.],
                    ];
                }
                let [w, h, z] = std::array::from_fn(|k| a[k] + (b[k] - a[k]) * (t - i as f64));
                let [x, y] = if self.centers.is_empty() {
                    [0., 0.]
                } else {
                    std::array::from_fn(|k| {
                        self.centers[i][k]
                            + (self.centers[i + 1][k] - self.centers[i][k]) * (t - i as f64)
                    })
                };
                return [[x, y, z], [w / 2., 0., 0.], [0., h / 2., 0.]];
            }
            Source::Guided(plan) => plan,
        };
        let (p, d, _) = path(plan, t);
        let f = unit(d);
        let y = unit(cross(f, self.guide));
        let x = cross(y, f);
        let (s, c) = (f64::from(plan.roll) + f64::from(plan.twist) * t / self.spans() as f64)
            .to_radians()
            .sin_cos();
        let [w, h] = self.size(t);
        [
            p,
            std::array::from_fn(|i| (c * x[i] + s * y[i]) * w / 2.),
            std::array::from_fn(|i| (c * y[i] - s * x[i]) * h / 2.),
        ]
    }
    pub(crate) fn point([p, u, v]: Frame, [x, y]: Pair) -> Point {
        std::array::from_fn(|i| p[i] + x * u[i] + y * v[i])
    }
}
