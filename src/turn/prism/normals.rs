//! Derive the normal of a trimmed vertical cylinder from its CAD arc.
//! A clipped last chord rarely has the same angle as its neighbour.
use super::*;
use crate::mesh::Mesh;

impl Boundary {
    pub(crate) fn has_arcs(&self) -> bool {
        self.faces
            .iter()
            .any(|f| f.cap.is_none() && f.bend.is_none() && f.rings[0][0].angle != 0.)
    }

    pub(crate) fn shade_arcs(&self, m: &Mesh, normals: &mut [Point]) {
        if !self.has_arcs() {
            return;
        }
        // Restrict each query to the wall's x interval. Faces have already
        // been split at creases. Do not match isolated points on a rim.
        let mut walls: Vec<_> = m
            .faces
            .iter()
            .filter(|f| f.iter().all(|&i| normals[i as usize][2].abs() < 1e-10))
            .collect();
        let x = |f: &[u32; 3]| m.vertices[f[0] as usize][0];
        walls.sort_unstable_by(|a, b| x(a).total_cmp(&x(b)));
        for face in &self.faces {
            if face.cap.is_some() || face.bend.is_some() {
                continue;
            }
            let e = face.rings[0][0];
            if e.angle == 0. {
                continue;
            }
            // The planar arrangement splits arcs at every quadrant.
            let high = face.rings[0][face.upper()].a[2];
            let r = norm(sub(xy(e.a), e.center));
            let lo = walls.partition_point(|f| x(f) < e.a[0].min(e.b[0]) - EPS);
            let hi = walls.partition_point(|f| x(f) <= e.a[0].max(e.b[0]) + EPS);
            for &f in &walls[lo..hi] {
                let p = f.map(|i| m.vertices[i as usize]);
                if !p.iter().all(|&v| {
                    v[2] >= e.a[2] - EPS
                        && v[2] <= high + EPS
                        && (0..2).all(|k| {
                            v[k] >= e.a[k].min(e.b[k]) - EPS && v[k] <= e.a[k].max(e.b[k]) + EPS
                        })
                        && (norm(sub(xy(v), e.center)) - r).abs() < EPS
                }) {
                    continue;
                }
                for &i in f {
                    let i = i as usize;
                    let [a, b] =
                        unit(sub(xy(m.vertices[i]), e.center)).map(|d| d * e.angle.signum());
                    if dot(xy(normals[i]), [a, b]) > 0.95 {
                        normals[i] = [a, b, 0.];
                    }
                }
            }
        }
    }
}
