//! Supported patch = coplanar triangle area clipped to the rectangular pad.
//! A single tangent edge has zero area. Stay in the part's local coordinates.
use crate::{design::Point, mesh::Mesh};

type XY = [f64; 2];
fn clip(poly: &[XY], axis: usize, sign: f64, bound: f64) -> Vec<XY> {
    let Some(mut a) = poly.last().copied() else {
        return vec![];
    };
    let mut out = Vec::with_capacity(poly.len() + 1);
    for &b in poly {
        let u = sign * a[axis] - bound;
        let v = sign * b[axis] - bound;
        if (u > 0.) != (v > 0.) {
            let t = u / (u - v);
            out.push(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t));
        }
        if v <= 0. {
            out.push(b)
        }
        a = b;
    }
    out
}
pub fn supported(mesh: &Mesh, center: Point, size: Point) -> f64 {
    let mut area = 0.;
    for face in &mesh.faces {
        let tri = face.map(|i| mesh.vertices[i as usize]);
        if tri.iter().any(|v| (v[0] - center[0]).abs() > 1e-7) {
            continue;
        }
        let mut p = tri.map(|v| [v[1] - center[1], v[2] - center[2]]).to_vec();
        for axis in 0..2 {
            for sign in [-1., 1.] {
                p = clip(&p, axis, sign, size[axis + 1] * 0.5)
            }
        }
        let sum: f64 = p
            .iter()
            .zip(p.iter().cycle().skip(1))
            .map(|(a, b)| a[0] * b[1] - b[0] * a[1])
            .sum();
        area += sum.abs() * 0.5;
    }
    area
}
