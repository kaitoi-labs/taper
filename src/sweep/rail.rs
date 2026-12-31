//! Circular sections normal to an open analytic space curve.
mod clearance;
mod wind;
use clearance::check;
pub(super) use clearance::validate;
const MAX_TURNS: u8 = 96;
use super::*;
use crate::mesh::{cross, dot, sub};
use wind::Winding;

const SPANS: usize = 8;
pub(crate) const MAX_KNOTS: usize = SPANS + 1;
// Compile through points to the existing cubic rail. Round each handle
// displacement once, so opposing handles share an exact tangent on the grid.
pub(crate) fn interpolate(knots: &[[Length; 3]]) -> Result<Vec<Length>> {
    let mut out = Vec::with_capacity(3 * (knots.len() * 3 - 2));
    for (i, &p) in knots.iter().enumerate() {
        let a = knots[i.saturating_sub(1)];
        let b = knots[(i + 1).min(knots.len() - 1)];
        if a == b || (i > 0 && p == a) {
            return Err(format!("spline point {} repeats or doubles back", i + 1));
        }
        let divisor = if i == 0 || i + 1 == knots.len() { 3 } else { 6 };
        for sign in -1..=1 {
            if (sign < 0 && i == 0) || (sign > 0 && i + 1 == knots.len()) {
                continue;
            }
            for k in 0..3 {
                let delta = b[k].nm() - a[k].nm();
                let handle = (delta + delta.signum() * (divisor / 2)) / divisor;
                out.push(Length::nanometres(p[k].nm() + sign * handle)?)
            }
        }
    }
    Ok(out)
}
// The same joints with every handle moved a fraction of the way to the
// spline through them. On one span that spline is the straight line.
pub(crate) fn ease(points: &[[Length; 3]], t: f64) -> Result<Vec<[Length; 3]>> {
    let joints: Vec<_> = points.iter().step_by(3).copied().collect();
    let calm = interpolate(&joints)?;
    let calm = calm.as_chunks::<3>().0;
    let last = points.len() - 1;
    if points.len() != calm.len() {
        return Err("rail expects cubic spans".into());
    }
    let nm = |p: [Length; 3]| p.map(|v| v.nm() as f64);
    let handle = |i: usize, j: usize| {
        let (a, b) = (
            sub(nm(points[i]), nm(points[j])),
            sub(nm(calm[i]), nm(calm[j])),
        );
        add(a.map(|v| v * (1. - t)), b, t)
    };
    // Whole micrometres are easier to copy into a script.
    let grid = |v: Point, size: f64| {
        let unit = if size >= 50_000. { 1000. } else { 1. };
        v.map(|x| (x / unit).round() * unit)
    };
    let mut out = points.to_vec();
    let mut place = |i: usize, j: usize, v: Point, n: f64| -> Result<()> {
        let [x, y, z] = add(nm(points[j]), v, n).map(|v| Length::nanometres(v as i64));
        out[i] = [x?, y?, z?];
        Ok(())
    };
    place(1, 0, grid(handle(1, 0), f64::MAX), 1.)?;
    place(last - 1, last, grid(handle(last - 1, last), f64::MAX), 1.)?;
    for j in (3..last).step_by(3) {
        let (back, ahead) = (handle(j - 1, j), handle(j + 1, j));
        let lengths = [norm(back), norm(ahead)];
        let along = unit(sub(unit(ahead), unit(back)));
        // Whole multiples of one step keep both sides exactly in line.
        let size = lengths[0].min(lengths[1]) / 20.;
        let step = grid(along.map(|v| v * size), size);
        let [a, b] = lengths.map(|l| (l / norm(step)).round());
        place(j - 1, j, step, -a)?;
        place(j + 1, j, step, b)?;
    }
    Ok(out)
}
/// Largest sampled distance between two rails with the same spans.
pub(crate) fn departure(a: &[[Length; 3]], b: &[[Length; 3]]) -> f64 {
    let at = |p: &[[Length; 3]], i: usize| cubic(&p[i / 32 * 3..], (i % 32) as f64 / 32.).0;
    (0..(a.len() - 1) / 3 * 32)
        .map(|i| norm(sub(at(a, i), at(b, i))))
        .fold(0., f64::max)
}
pub(crate) const MAX_POLES: usize = 3 * SPANS + 1;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Path {
    Helix {
        radius: Length,
        rise: Length,
        turns: u8,
        left: bool,
    },
    Coil {
        guide: Vec<[Length; 3]>,
        radius: Length,
        turns: u8,
        left: bool,
        phase: i16,
        leads: Option<Box<[[Length; 3]]>>,
    },
    Cubic(Vec<[Length; 3]>),
}
#[derive(Debug, Clone, PartialEq)]
pub struct Tube {
    path: Path,
    pub(crate) radius: f64,
    winding: Option<Box<Winding>>,
    axis: Point,
    length: f64,
}

fn add(p: Point, d: Point, s: f64) -> Point {
    std::array::from_fn(|i| p[i] + d[i] * s)
}
fn norm(v: Point) -> f64 {
    dot(v, v).sqrt()
}
fn unit(v: Point) -> Point {
    let n = norm(v);
    v.map(|x| x / n)
}
pub(super) fn cubic(p: &[[Length; 3]], t: f64) -> (Point, Point, Point) {
    bezier(std::array::from_fn(|i| p[i].map(Length::mm)), t)
}
fn bezier([a, b, c, d]: [Point; 4], t: f64) -> (Point, Point, Point) {
    let mix = |a, b| add(a, sub(b, a), t);
    let (l, m, r) = (mix(a, b), mix(b, c), mix(c, d));
    let (u, v) = (mix(l, m), mix(m, r));
    (
        mix(u, v),
        sub(v, u).map(|x| 3. * x),
        sub(sub(r, m), sub(m, l)).map(|x| 6. * x),
    )
}

impl Tube {
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn diameter(&self) -> f64 {
        2. * self.radius
    }

    pub(crate) fn resolve(diameter: Length, path: &Path) -> Result<Self> {
        let r = diameter.positive("wire diameter")?.mm() / 2.;
        let winding = match path {
            Path::Coil {
                guide,
                radius,
                turns,
                left,
                phase,
                leads,
            } => Some(Box::new(Winding::new(
                guide,
                r,
                *radius,
                *turns,
                *left,
                *phase,
                leads.as_deref(),
            )?)),
            _ => None,
        };
        let (axis, length) = Self::geometry(r, path, winding.as_deref()).map_err(|mut err| {
            // Probe a few whole-micrometre alternatives only after rejection.
            // Never resize the wire or change its fitted path.
            if let Path::Cubic(p) = path {
                for scale in [0.9, 0.75, 0.5, 0.25] {
                    let um = (r * 2000. * scale).floor();
                    if um >= 1. && validate(p, um / 2000., None).is_ok() {
                        err.push_str(&format!(
                            ". If thickness is flexible, diameter {um}um passes this path check"
                        ));
                        break;
                    }
                }
            }
            err
        })?;
        Ok(Self {
            path: path.clone(),
            radius: r,
            winding,
            axis,
            length,
        })
    }
    pub(super) fn clears(&self, r: f64) -> bool {
        Self::geometry(r, &self.path, self.winding.as_deref()).is_ok()
    }
    fn geometry(r: f64, path: &Path, winding: Option<&Winding>) -> Result<(Point, f64)> {
        Ok(match path {
            Path::Helix {
                radius,
                rise,
                turns,
                ..
            } => {
                let a = radius.positive("centerline radius")?.mm();
                let h = rise.positive("centerline rise")?.mm();
                if !(1..=MAX_TURNS).contains(turns) || r >= a {
                    return Err(format!("helix needs 1 to {MAX_TURNS} turns and a centerline radius larger than the wire radius"));
                }
                // At 1-x turns, 0 <= x <= 1/2, the radial chord is
                // 2a sin(pi x) >= 4ax. Minimize its squared lower bound
                // plus pitch²(1-x)². Later turns have more axial clearance.
                let pitch = h / f64::from(*turns);
                let diameter = 4. * a * pitch / (4. * a).hypot(pitch);
                if diameter <= 2. * r {
                    return Err("helix pitch too small to guarantee turn clearance".into());
                }
                ([0.; 3], h.hypot(a * TAU * f64::from(*turns)))
            }
            Path::Coil { .. } => ([0.; 3], winding.unwrap().length(r)?),
            Path::Cubic(p) => validate(p, r, None)?,
        })
    }
    pub(crate) fn volume(&self) -> f64 {
        PI * self.radius.powi(2) * self.length
    }
    pub(crate) fn extent(&self) -> f64 {
        self.radius
            + match &self.path {
                Path::Helix { radius, .. } => radius.mm(),
                Path::Coil { .. } => self.winding.as_ref().unwrap().extent(),
                Path::Cubic(p) => p.iter().map(|v| v[0].mm().abs()).fold(0., f64::max),
            }
    }
    pub(crate) fn spans(&self) -> usize {
        match &self.path {
            Path::Coil { turns, leads, .. } => {
                usize::from(*turns) + 2 * usize::from(leads.is_some())
            }
            Path::Helix { turns, .. } => usize::from(*turns),
            Path::Cubic(p) => (p.len() - 1) / 3,
        }
    }
    // One parameter interval per turn or cubic. The same basis defines
    // the mesh, fitted STEP surface, both cap planes and their edges.
    pub(crate) fn frame(&self, t: f64) -> [Point; 3] {
        let (p, u, tangent) = match &self.path {
            Path::Helix {
                radius,
                rise,
                turns,
                left,
            } => {
                let a = radius.mm();
                let h = rise.mm() / f64::from(*turns);
                let w = if *left { -TAU } else { TAU };
                let (s, c) = (t.fract() * w).sin_cos();
                (
                    [a * c, a * s, h * t],
                    [c, s, 0.],
                    unit([-a * w * s, a * w * c, h]),
                )
            }
            Path::Coil { .. } => self.winding.as_ref().unwrap().frame(t),
            Path::Cubic(points) => {
                let i = (t as usize).min(self.spans() - 1);
                let (p, d, _) = cubic(&points[3 * i..], t - i as f64);
                let f = unit(d);
                (p, unit(cross(self.axis, f)), f)
            }
        };
        [p, u, cross(tangent, u)]
    }
    pub(crate) fn section(&self, t: f64, x: f64, y: f64) -> Point {
        let [p, u, v] = self.frame(t);
        add(add(p, u, x * self.radius), v, y * self.radius)
    }
    // One ring per step and two caps with n - 2 triangles each.
    pub(crate) fn fixed_path_faces(&self, n: usize) -> Option<usize> {
        matches!(self.path, Path::Cubic(_)).then(|| 2 * n * (n * self.spans() + 1) - 4)
    }

    // Retain all n directions and all knots. Bound longitudinal error by
    // the same angular scale as the ring and refine where the path bends.
    pub(crate) fn fit_path(&self, n: usize) -> Result<Mesh> {
        let target = 2. * self.radius * (PI / n as f64).powi(2);
        let mesh = self.inscribed(n, Some(target), n, 64)?;
        if (mesh.volume() / self.volume() - 1.).abs() > 0.0048 {
            return Err("path sampling exceeds the volume tolerance".into());
        }
        Ok(mesh)
    }
    pub(crate) fn mesh(&self, n: usize, sag: Option<f64>) -> Result<Mesh> {
        self.inscribed(n, sag, 44, 64)
    }
    pub(super) fn inscribed(
        &self,
        n: usize,
        sag: Option<f64>,
        minimum: usize,
        per_turn: usize,
    ) -> Result<Mesh> {
        let r = self.radius;
        let count = match sag {
            Some(s) => ((PI * (r / (0.6 * s)).sqrt()).ceil() as usize)
                .max(minimum)
                .next_multiple_of(4),
            None => n,
        };
        if count > 512 {
            return Err("wire resolution exceeds 512 segments".into());
        }
        let mut levels = vec![0.];
        let angle = TAU / count as f64;
        // Refine only the portions that bend. Test intermediate frames to
        // catch inflections whose midpoint lies on the endpoint chord.
        let departure = |lo: f64, hi: f64| {
            let a = self.frame(lo);
            let b = self.frame(hi);
            let delta = |k: usize| sub(b[k], a[k]);
            let drift = angle * norm(delta(1)).hypot(norm(delta(2))) * 0.25;
            let at = |w: f64| {
                let p = self.frame(lo + (hi - lo) * w);
                let dev = |k: usize| norm(sub(p[k], add(a[k], delta(k), w)));
                dev(0) + r * (dev(1).hypot(dev(2)) + drift + angle * angle / 8.)
            };
            at(0.5).max(at(0.25)).max(at(0.75))
        };
        let limit = crate::mesh::MAX_TRIANGLES / (2 * count);
        let mut pending = vec![];
        for i in 0..self.spans() {
            let steps = match (&self.path, sag) {
                (_, None) => n,
                (Path::Coil { .. } | Path::Helix { .. }, _) => per_turn,
                _ => 1,
            };
            pending.extend(
                (1..=steps)
                    .rev()
                    .map(|j| i as f64 + j as f64 / steps as f64),
            );
            while let Some(hi) = pending.pop() {
                if levels.len() + pending.len() >= limit || pending.len() > steps + 24 {
                    return Err("tube mesh budget exceeded".into());
                }
                let lo = *levels.last().unwrap();
                if sag.is_some_and(|s| departure(lo, hi) > s * 0.95) {
                    pending.extend([hi, (lo + hi) / 2.]);
                } else {
                    levels.push(hi);
                }
            }
        }
        let left = matches!(
            self.path,
            Path::Helix { left: true, .. } | Path::Coil { left: true, .. }
        );
        strips(count, &levels, !left, |t, angle| {
            self.section(t, angle.cos(), angle.sin())
        })
    }
}
