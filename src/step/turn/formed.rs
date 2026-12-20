//! One fitted latitude per profile station. Consecutive strips reuse
//! both the boundary curve and its poles, including across the seam.
use super::*;
use crate::turn::pull::Pull;
struct Row {
    vertices: Vec<Id>,
    points: Vec<Point>,
    edges: Ring,
    poles: Vec<Vec<Id>>,
}
impl Writer {
    pub(crate) fn formed(
        &mut self,
        label: &str,
        body: &Body,
        pull: &Pull,
        sign: f64,
    ) -> Result<Id> {
        let mut p = *pull;
        if sign < 0. {
            p.direction = PI - p.direction
        }
        let angles = [-PI, -p.half, 0., p.half, PI];
        let mut rows = vec![];
        let mut faces = vec![];
        let mut section: Vec<_> = body.bands.iter().map(|b| b.a).collect();
        let closed = section[0][0] != 0.;
        if !closed {
            section.push(body.bands.last().unwrap().b)
        }
        for &v in &section {
            if v[0] == 0. {
                rows.push(None);
                continue;
            }
            let points: Vec<_> = angles[..4].iter().map(|&a| p.point(v, a)).collect();
            let vertices: Vec<_> = points.iter().map(|&x| self.vertex(x)).collect();
            rows.push(Some(Row {
                points,
                vertices,
                edges: vec![],
                poles: vec![],
            }));
        }
        for (i, ab) in angles.windows(2).enumerate() {
            let j = (i + 1) % 4;
            // The map is affine in radius, height and pull amplitude.
            // Fit a common basis at the two extremal radii.
            let scale = body.radius();
            let [base, top] = controls::<2>(|k, t| {
                let a = ab[0] + (ab[1] - ab[0]) * t;
                p.point([scale, k as f64 * p.end()], a)
            })?;
            for (r, &v) in rows.iter_mut().zip(&section) {
                let Some(r) = r else { continue };
                let poles: Vec<_> = base
                    .iter()
                    .zip(&top)
                    .map(|(a, b)| {
                        let mut out = std::array::from_fn(|k| {
                            a[k] * (v[0] / scale) + (b[k] - a[k]) * p.lift(v[1])
                        });
                        out[2] += v[1] - p.end() * p.lift(v[1]);
                        out
                    })
                    .collect();
                let ids = poles.into_iter().map(|x| self.point(x)).collect::<Vec<_>>();
                r.edges
                    .push(self.spline_ids(r.vertices[i], r.vertices[j], &ids, fit::DEG));
                r.poles.push(ids);
            }
        }
        for (i, b) in body.bands.iter().enumerate() {
            match (&rows[i], &rows[(i + 1) % rows.len()]) {
                (Some(a), Some(b)) => {
                    let mut ribs = vec![];
                    for k in 0..4 {
                        let line = self.line(a.points[k], unit(sub(b.points[k], a.points[k])));
                        ribs.push(self.edge(a.vertices[k], b.vertices[k], line))
                    }
                    for k in 0..4 {
                        let s = self.ruled_strip(&a.poles[k], &b.poles[k]);
                        let wire = vec![a.edges[k], ribs[(k + 1) % 4], -b.edges[k], -ribs[k]];
                        faces.push(self.face(s, &[wire], false));
                    }
                }
                (lo, hi) => {
                    let surf = self.plane([0., 0., b.a[1]], Z, X);
                    let up = lo.is_some();
                    let wire = if let Some(r) = lo {
                        r.edges.clone()
                    } else {
                        reverse(&hi.as_ref().unwrap().edges)
                    };
                    faces.push(self.face(surf, &[wire], up));
                }
            }
        }
        let shell = self.entity(format!("CLOSED_SHELL('',({}))", refs(&faces)));
        Ok(self.entity(format!("MANIFOLD_SOLID_BREP('{label}',#{shell})")))
    }
}
