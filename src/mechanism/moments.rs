//! Mass distribution of a closed part, independent of rendering and simulator conventions.
//! Keep central second moments in mm². Convert to an inertia tensor in SI only on output.
use crate::{frame::Frame, mesh::Mesh, Result};
use serde::Serialize;
use std::array::from_fn as array;
pub type Point = [f64; 3];
pub(super) type Matrix = [Point; 3];
pub fn add(a: Point, b: Point) -> Point {
    array(|i| a[i] + b[i])
}
pub fn sub(a: Point, b: Point) -> Point {
    array(|i| a[i] - b[i])
}
pub fn scale(a: Point, s: f64) -> Point {
    a.map(|v| v * s)
}
pub fn dot(a: Point, b: Point) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}
pub fn cross([x, y, z]: Point, [u, v, w]: Point) -> Point {
    [y * w - z * v, z * u - x * w, x * v - y * u]
}
pub fn along(m: Matrix, u: Point) -> f64 {
    dot(u, m.map(|row| dot(row, u)))
}
fn tensor(f: impl Fn(usize, usize) -> f64) -> Matrix {
    array(|i| array(|j| f(i, j)))
}
fn trace(a: Matrix) -> f64 {
    a[0][0] + a[1][1] + a[2][2]
}
fn positive(a: Matrix) -> bool {
    a.iter().flatten().all(|x| x.is_finite())
        && a[0][0] > 0.
        && a[0][0] * a[1][1] > a[0][1] * a[1][0]
        && dot(a[0], cross(a[1], a[2])) > 0.
}
// Columns of the part frame take local coordinates into world space, including mirrors.
pub(super) fn rotate(frame: Frame, m: Matrix) -> Matrix {
    let r = tensor(|i, j| frame.axes[j][i]);
    tensor(|i, j| dot(r[i], m.map(|row| dot(row, r[j]))))
}

// Invert I = tr(S) Id - S, with S the mass-weighted central second moment.
// Positive definiteness of I alone would accept impossible principal moments.
fn second_moment(i: Matrix) -> Matrix {
    let half = trace(i) * 0.5;
    tensor(|a, b| if a == b { half - i[a][b] } else { -i[a][b] })
}

pub(super) fn inertia([xx, yy, zz, xy, xz, yz]: [f64; 6]) -> Result<Matrix> {
    let i = [[xx, xy, xz], [xy, yy, yz], [xz, yz, zz]];
    // Check at unit scale to keep the determinant test independent of object size.
    let sum = trace(i);
    let scaled = i.map(|row| scale(row, sum.recip()));
    if sum <= 0. || !positive(scaled) || !positive(second_moment(scaled)) {
        return Err("expected a positive 3D inertia tensor satisfying strict principal moment triangle inequalities".into());
    }
    Ok(i)
}

#[derive(Clone, Copy)]
pub struct Shape {
    pub volume: f64,
    pub center: Point,
    spread: Matrix,
    pub mid: Point,
    pub size: Point,
}
impl Shape {
    pub fn integrate(mesh: &Mesh) -> Result<Self> {
        if mesh.vertices.is_empty() || mesh.faces.is_empty() {
            return Err("empty solid".into());
        }
        let mut lo = mesh.vertices[0];
        let mut hi = lo;
        for v in &mesh.vertices {
            for i in 0..3 {
                lo[i] = lo[i].min(v[i]);
                hi[i] = hi[i].max(v[i]);
            }
        }
        let mid = scale(add(lo, hi), 0.5);
        // Oriented tetrahedra about a nearby point. Holes subtract their contribution.
        let (mut volume, mut sum, mut raw) = (0., [0.; 3], [[0.; 3]; 3]);
        for face in &mesh.faces {
            let [a, b, c] = face.map(|i| sub(mesh.vertices[i as usize], mid));
            let dv = dot(a, cross(b, c)) / 6.;
            let s = add(add(a, b), c);
            volume += dv;
            sum = add(sum, scale(s, dv / 4.));
            for i in 0..3 {
                for j in i..3 {
                    raw[i][j] += dv / 20. * (s[i] * s[j] + a[i] * a[j] + b[i] * b[j] + c[i] * c[j]);
                }
            }
        }
        if !(volume.is_finite() && volume > 0.) {
            return Err("nonpositive signed volume".into());
        }
        let offset = scale(sum, volume.recip());
        let spread = tensor(|i, j| raw[i.min(j)][i.max(j)] / volume - offset[i] * offset[j]);
        if !positive(spread) {
            return Err("invalid central moments".into());
        }
        Ok(Self {
            volume,
            center: add(mid, offset),
            spread,
            mid,
            size: sub(hi, lo),
        })
    }
    pub(super) fn set_inertia(&mut self, i: Matrix, mass: f64) {
        // Per unit mass, in mm², just like the integrated mesh.
        self.spread = second_moment(i).map(|row| scale(row, 1e6 / mass));
    }
    pub fn locate(self, frame: Frame, mass: f64) -> Distribution {
        let spread = rotate(frame, self.spread);
        Distribution {
            mass,
            center: frame.point(self.center),
            spread,
        }
    }
}
pub struct Distribution {
    mass: f64,
    center: Point,
    spread: Matrix,
}
#[derive(Serialize, Clone, Copy, Debug)]
pub struct Properties {
    pub mass_kg: f64,
    pub center_mm: Point,
    pub inertia_kg_m2: Matrix,
}
impl Properties {
    pub fn combine(parts: &[Distribution]) -> Result<Self> {
        let mass = parts.iter().map(|x| x.mass).sum::<f64>();
        if !mass.is_finite() || mass <= 0. || parts.iter().any(|x| x.mass <= 0.) {
            return Err("invalid mass".into());
        }
        let origin = parts[0].center;
        let center = add(
            origin,
            parts.iter().fold([0.; 3], |c, p| {
                add(c, scale(sub(p.center, origin), p.mass / mass))
            }),
        );
        let m = tensor(|i, j| {
            parts
                .iter()
                .map(|p| {
                    let d = sub(p.center, center);
                    p.mass * (p.spread[i][j] + d[i] * d[j])
                })
                .sum::<f64>()
                * 1e-6
        });
        // Positive second moments enforce the principal moment triangle inequalities.
        let inertia = tensor(|i, j| {
            if i == j {
                trace(m) - m[i][i]
            } else {
                -0.5 * (m[i][j] + m[j][i])
            }
        });
        if !positive(m) || !positive(inertia) {
            return Err("impossible inertia".into());
        }
        Ok(Self {
            mass_kg: mass,
            center_mm: center,
            inertia_kg_m2: inertia,
        })
    }
    pub fn about(self, pivot: Point, axis: Point) -> f64 {
        let r = cross(sub(self.center_mm, pivot), axis);
        along(self.inertia_kg_m2, axis) + self.mass_kg * dot(r, r) * 1e-6
    }
}
