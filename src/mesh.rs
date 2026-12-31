//! Indexed approximation in part-local millimetres. CAD never reads this module.
pub(crate) mod collision;
pub(crate) mod finish;
pub(crate) mod paint;
pub(crate) mod quad;
mod quality;
pub(crate) mod shading;
use crate::{
    design::Point,
    eval::{Bore, Solid},
    Result,
};
use quality::check_segments;
pub use quality::{chord_segments, Resolution};
use std::{cmp::Ordering, f64::consts::TAU};

// Conservative limits for treating adjacent triangles as one quad.
pub(crate) const QUAD_WARP: f64 = 0.002;
pub(crate) const QUAD_COSINE: f64 = 0.999;

pub(crate) const MAX_TRIANGLES: usize = 1_000_000;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Mesh {
    pub vertices: Vec<Point>,
    pub faces: Vec<[u32; 3]>,
}
impl Mesh {
    pub fn volume(&self) -> f64 {
        self.faces
            .iter()
            .map(|&tri| {
                let [a, b, c] = tri.map(|i| self.vertices[i as usize]);
                dot(a, cross(b, c)) / 6.
            })
            .sum()
    }
    pub(crate) fn validate(&self) -> Result<()> {
        // A closed surface traverses each edge once in each direction.
        // Keep both u32 indices in each key. Matching sorted lists prove
        // opposite traversal only after checking each list for duplicates.
        const DUPLICATE: &str = "collapsed or repeated edge";
        let key = |a: u32, b: u32| (u64::from(a) << 32) | u64::from(b);
        let per_direction = self.faces.len() * 3 / 2;
        let mut forward = Vec::with_capacity(per_direction);
        let mut reverse = Vec::with_capacity(per_direction);
        for &[a, b, c] in &self.faces {
            for (u, v) in [(a, b), (b, c), (c, a)] {
                match u.cmp(&v) {
                    Ordering::Less => forward.push(key(u, v)),
                    Ordering::Greater => reverse.push(key(v, u)),
                    Ordering::Equal => {
                        return Err(DUPLICATE.into());
                    }
                }
            }
        }
        for edges in [&mut forward, &mut reverse] {
            edges.sort_unstable();
            if edges.windows(2).any(|w| w[0] == w[1]) {
                return Err(DUPLICATE.into());
            }
        }
        if forward != reverse || self.volume() <= 0. {
            return Err("open mesh or wrong winding".into());
        }
        Ok(())
    }
}
pub(crate) fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub(crate) fn cross(a: Point, b: Point) -> Point {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
pub(crate) fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

struct Builder {
    mesh: Mesh,
    h: f64,
    n: usize,
}
impl Builder {
    // Each bottom vertex has a top partner at the next index.
    fn pair(&mut self, x: f64, y: f64) -> u32 {
        let i = self.mesh.vertices.len() as u32;
        self.mesh.vertices.extend([[x, y, 0.], [x, y, self.h]]);
        i
    }
    fn cap(&mut self, a: u32, b: u32, c: u32) {
        self.mesh.faces.extend([[c, b, a], [a + 1, b + 1, c + 1]]);
    }
    fn wall(&mut self, a: u32, b: u32) {
        self.mesh.faces.extend([[a, b, b + 1], [a, b + 1, a + 1]]);
    }
    fn ring(&mut self, x: f64, y: f64, r: f64) -> Vec<u32> {
        (0..self.n)
            .map(|i| {
                let (s, c) = (TAU * i as f64 / self.n as f64).sin_cos();
                self.pair(x + r * c, y + r * s)
            })
            .collect()
    }
    fn cylinder(&mut self, r: f64, angles: &[f64]) {
        let center = self.pair(0., 0.);
        let ring = if angles.is_empty() {
            self.ring(0., 0., r)
        } else {
            angles
                .iter()
                .map(|a| self.pair(r * a.cos(), r * a.sin()))
                .collect()
        };
        for i in 0..ring.len() {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            self.wall(a, b);
            self.cap(center, a, b);
        }
    }
    fn plate(&mut self, w: f64, d: f64, bevel: f64, holes: &[Bore]) {
        let mut left = -w / 2.;
        let mut joint: Option<[u32; 2]> = None;
        for i in 0..holes.len().max(1) {
            let end = i + 1 >= holes.len();
            let right = if end {
                w / 2.
            } else {
                (holes[i].x + holes[i + 1].x) / 2.
            };
            let points = crate::outline::rectangle(
                left,
                right,
                d,
                if i == 0 { bevel } else { 0. },
                if end { bevel } else { 0. },
            );
            let ids: Vec<_> = points
                .iter()
                .map(|&[x, y]| {
                    if x == left {
                        if let Some([lo, hi]) = joint {
                            return if y < 0. { lo } else { hi };
                        }
                    }
                    self.pair(x, y)
                })
                .collect();
            let m = ids.len();
            let mut support = Vec::new();
            let n = if holes.get(i).is_some_and(|v| v.hex) {
                6
            } else {
                self.n
            };
            for j in 0..m {
                let k = (j + 1) % m;
                let [x, y] = points[j];
                let [u, v] = points[k];
                if !(x == u && ((x == left && i > 0) || (x == right && !end))) {
                    self.wall(ids[j], ids[k]);
                }
                // Supporting inner vertex in the outward normal of each outer edge.
                let angle = (x - u).atan2(v - y);
                support
                    .push(((angle / TAU * n as f64).round() as i32).rem_euclid(n as i32) as usize);
            }
            if let Some(hole) = holes.get(i) {
                let ring: Vec<_> = crate::outline::polygon(hole.x, hole.y, hole.radius, n)
                    .iter()
                    .map(|&[x, y]| self.pair(x, y))
                    .collect();
                for j in 0..m {
                    let k = (j + 1) % m;
                    let mut a = support[j];
                    self.cap(ids[j], ids[k], ring[a]);
                    while a != support[k] {
                        let b = (a + 1) % n;
                        self.wall(ring[b], ring[a]);
                        self.cap(ids[k], ring[b], ring[a]);
                        a = b;
                    }
                }
            } else {
                for j in 1..m - 1 {
                    self.cap(ids[0], ids[j], ids[j + 1]);
                }
            }
            joint = Some([ids[0], ids[1]]);
            left = right;
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sampling {
    Grid,
    // Replay only. No public layout can select this mode.
    LegacyOpenings,
    LegacyFront,
    Contour,
    // Single local retry for a cut turned part. Never a scene layout.
    Detail,
    // OBJ retry on splines. Retain all height samples on adjacent rails.
    FullRails,
    // Keep radial resolution when fixed cubic paths exceed the assembly budget.
    PathBudget,
    Shared,
    Compact,
    /// Independent grids for turned parts with matching cylindrical seats linked.
    Assembly,
    /// Assembly with smaller wire meshes. Explicit opt-in for display.
    Lightweight,
}
/// Mesh layout leaves the nominal solid and CAD delivery unchanged.
#[derive(Clone, Copy, Debug, Default)]
pub enum Layout {
    /// OBJ only. Insert selectable rings across elongated quad strips.
    Loops,
    /// OBJ only. Add two support strips along sharp edges.
    Seams,
    Rings,
    #[default]
    Shared,
    Compact,
    /// Independent grids for turned parts with matching cylindrical seats linked.
    Assembly,
    /// Assembly with smaller wire meshes. Explicit opt-in for display.
    Lightweight,
}
impl Layout {
    pub(crate) fn check(self, obj: bool) -> Result<()> {
        if !obj && matches!(self, Self::Loops | Self::Seams) {
            return Err("this layout requires an OBJ export".into());
        }
        Ok(())
    }
    pub(crate) fn sampling(self) -> Sampling {
        match self {
            Self::Rings => Sampling::Contour,
            Self::Shared | Self::Loops | Self::Seams => Sampling::Shared,
            Self::Compact => Sampling::Compact,
            Self::Assembly => Sampling::Assembly,
            Self::Lightweight => Sampling::Lightweight,
        }
    }
}
pub fn tessellate(s: &Solid, quality: impl Into<Resolution>) -> Result<Mesh> {
    sampled(s, quality.into(), Sampling::Shared)
}
pub(crate) fn sampled(s: &Solid, quality: Resolution, mode: Sampling) -> Result<Mesh> {
    sampled_on(s, quality, mode, &[])
}
pub(crate) fn sampled_on(
    s: &Solid,
    quality: Resolution,
    mode: Sampling,
    angles: &[f64],
) -> Result<Mesh> {
    let n = quality.radial;
    check_segments(n)?;
    let mut b = Builder {
        mesh: Mesh::default(),
        h: 0.,
        n,
    };
    match s {
        Solid::Cast(body) => b.mesh = body.surface(),
        Solid::Grooved(body) => b.mesh = body.mesh.clone(),
        Solid::Composite(c) => b.mesh = c.mesh(quality, mode)?,
        Solid::Shell(s) => b.mesh = s.mesh(n, mode)?,
        Solid::Revolve(r) => b.mesh = r.sample(quality, mode, angles)?,
        Solid::Panel(p) => b.mesh = p.mesh(quality)?,
        Solid::Dish(d) => b.mesh = d.mesh(quality)?,
        Solid::Extrude(r) => {
            let compact = matches!(mode, Sampling::Compact | Sampling::Assembly)
                && r.boundary.rounding.is_none()
                && (r.arc_radius() == 0.
                    || matches!(
                        r.stock(),
                        crate::turn::Blank::Filleted { .. }
                            | crate::turn::Blank::RoundedPolygon { .. }
                    ));
            b.mesh = r.boundary.extrusion(quality, compact, mode)?;
        }
        Solid::Sheet(s) => b.mesh = s.mesh(quality.adaptive)?,
        Solid::Route(t) => b.mesh = t.mesh(n, quality.adaptive, mode)?,
        Solid::Tube(t) => {
            b.mesh = match (mode, quality.adaptive) {
                (Sampling::PathBudget, None) => t.fit_path(n)?,
                (Sampling::Compact, Some(s)) => t.compact(n, quality.wire_target(t, s), true)?,
                _ => t.mesh(n, quality.adaptive)?,
            }
        }
        Solid::Sweep(s) => {
            b.mesh = match quality.adaptive {
                Some(t) => s.by_chord(t)?,
                None => s.mesh(n)?,
            }
        }
        Solid::Plate {
            bevel,
            width,
            depth,
            height,
            holes,
        } => {
            b.h = *height;
            b.plate(*width, *depth, *bevel, holes)
        }
        Solid::Cylinder { radius, height } => {
            b.h = *height;
            b.cylinder(*radius, angles)
        }
    }
    b.mesh.validate()?;
    Ok(b.mesh)
}
