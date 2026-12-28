//! Horizontal elliptic sections following a parabolic rail. Preserve all lip breakpoints.
mod compact;
pub mod rail;
pub mod route;
mod sample;
pub mod sheet;
use crate::{
    design::{Length, Point},
    mesh::Mesh,
    Result,
};
use std::f64::consts::{PI, TAU};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Sweep {
    pub radii: [Length; 2],
    pub tip: [Length; 2],
    pub height: Length,
    pub bow: Length,
    pub twist: i16,
    pub lip: Option<[Length; 3]>,
}
impl Sweep {
    pub fn check(&self) -> Result<()> {
        crate::design::checked_degrees(self.twist)?;
        self.height.positive("sweep height")?;
        for r in self.radii.into_iter().chain(self.tip) {
            r.positive("sweep radius")?;
        }
        if let Some([peak, half, rise]) = self.lip {
            half.positive("lip half width")?;
            if peak.nm() <= half.nm() || peak.nm() + half.nm() >= self.height.nm() || rise.nm() < 0
            {
                return Err("lip must lie inside the sweep, with nonnegative rise".into());
            }
        }
        Ok(())
    }
    fn base(&self, t: f64) -> [f64; 2] {
        std::array::from_fn(|i| {
            let a = self.radii[i].mm();
            a + (self.tip[i].mm() - a) * t
        })
    }
    fn section(&self, z: f64) -> [f64; 2] {
        let delta = self.lip.map_or(0., |lip| {
            let [p, w, r] = lip.map(Length::mm);
            r * (1. - (z - p).abs() / w).max(0.)
        });
        self.base(z / self.height.mm()).map(|a| a + delta)
    }
    pub fn volume(&self) -> f64 {
        let [a, b] = self.radii.map(Length::mm);
        let [c, d] = self.tip.map(Length::mm);
        let h = self.height.mm();
        // Exact integral of the product of two linear radii. On the
        // symmetric lip the linear cross term uses the center radii.
        let area = (a * b + c * d) * 0.5 - (a - c) * (b - d) / 6.;
        let extra = self.lip.map_or(0., |lip| {
            let [p, w, r] = lip.map(Length::mm);
            let [x, y] = self.base(p / h);
            w * ((x + y) * r + 2. * r * r / 3.)
        });
        PI * (area * h + extra)
    }
    pub(crate) fn extent(&self) -> f64 {
        let radius = self.radii.into_iter().chain(self.tip).max().unwrap();
        radius.mm() + self.bow.mm().abs() + self.lip.map_or(0., |v| v[2].mm())
    }
    fn corners(&self) -> Option<[f64; 3]> {
        let [p, w, _] = self.lip?.map(Length::mm);
        Some([p - w, p, p + w])
    }
    pub(crate) fn levels(&self) -> Vec<f64> {
        let mut levels = vec![0.];
        if self.lip.is_some_and(|v| v[2].nm() > 0) {
            levels.extend(self.corners().unwrap());
        }
        levels.push(self.height.mm());
        levels
    }
    pub fn point(&self, z: f64, angle: f64) -> Point {
        self.section_point(z, [angle.cos(), angle.sin()])
    }
    // Unit-circle coordinates also map the off-curve control points of
    // rational quadratic arcs to their exact positions on each section.
    pub(crate) fn section_point(&self, z: f64, [x, y]: [f64; 2]) -> Point {
        let [a, b] = self.section(z);
        let t = z / self.height.mm();
        let (sn, cs) = (f64::from(self.twist).to_radians() * t).sin_cos();
        let (u, v) = (a * x, b * y);
        [
            4. * self.bow.mm() * t * (1. - t) + cs * u - sn * v,
            sn * u + cs * v,
            z,
        ]
    }
    pub(crate) fn mesh(&self, n: usize) -> Result<Mesh> {
        self.check()?;
        let h = self.height.mm();
        let divisions = (n / 2).max(usize::from(self.twist.unsigned_abs()).div_ceil(6));
        // Fixed-count archives retain explicit zero-rise stations.
        let marks = self.corners();
        let mut stations: Vec<_> = (0..=divisions)
            .map(|i| h * i as f64 / divisions as f64)
            .filter(|&z| marks.iter().flatten().all(|s| (z - s).abs() > 1e-9))
            .collect();
        stations.extend(marks.into_iter().flatten());
        stations.sort_by(f64::total_cmp);
        self.strips(n, &stations)
    }
    fn strips(&self, n: usize, stations: &[f64]) -> Result<Mesh> {
        strips(n, stations, self.twist > 0, |z, a| self.point(z, a))
    }
}
fn strips<T: Copy>(
    n: usize,
    stations: &[T],
    forward: bool,
    point: impl Fn(T, f64) -> Point,
) -> Result<Mesh> {
    let mut mesh = Mesh::default();
    for (k, &z) in stations.iter().enumerate() {
        for i in 0..n {
            mesh.vertices.push(point(z, TAU * i as f64 / n as f64));
            if k > 0 {
                let a = ((k - 1) * n + i) as u32;
                let b = ((k - 1) * n + (i + 1) % n) as u32;
                // Join across the twist. Reversing handedness must mirror the
                // triangulation as well as the stations, even on a narrow lip.
                let (c, d) = (a + n as u32, b + n as u32);
                mesh.faces.extend(if forward {
                    [[a, b, c], [b, d, c]]
                } else {
                    [[a, b, d], [a, d, c]]
                });
            }
        }
    }
    let last = ((stations.len() - 1) * n) as u32;
    for i in 1..n as u32 - 1 {
        mesh.faces
            .extend([[0, i + 1, i], [last, last + i, last + i + 1]]);
    }
    Ok(mesh)
}

// Remove unused vertices inside cutouts.
pub(crate) fn compact(m: &mut Mesh) {
    let mut remap = vec![0; m.vertices.len()];
    for &v in m.faces.iter().flatten() {
        remap[v as usize] = 1
    }
    let mut next = 0;
    for (i, id) in remap.iter_mut().enumerate() {
        if *id == 1 {
            m.vertices[next] = m.vertices[i];
            *id = next as u32;
            next += 1;
        }
    }
    m.vertices.truncate(next);
    for v in m.faces.iter_mut().flatten() {
        *v = remap[*v as usize]
    }
}
