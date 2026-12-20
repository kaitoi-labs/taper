//! Split the formed sector and the unmodified arc at their common boundaries.
use super::*;
use crate::mesh::{Resolution, MAX_TRIANGLES};

impl pull::Pull {
    pub(super) fn mesh(&self, b: &Body, q: Resolution) -> Result<Mesh> {
        let n = q.radial.max(40);
        let h = self.half;
        let size = self.reach.hypot(self.drop);
        let sag = q.chord.unwrap_or(b.radius * (1. - (PI / n as f64).cos()));
        // Linear interpolation error <= max |p''| * step² / 8.
        // Reserve half for the cross term on a diagonal in a formed band.
        let curvature = b.radius + 3. * self.reach / h + 6. * size / (h * h);
        let inner = ((h * (curvature / (4. * sag)).sqrt()).ceil() as usize).max(6);
        let outer = (((PI - h) * n as f64 / PI).ceil() as usize).max(2);
        let count = 2 * (inner + outer);
        if count > MAX_TRIANGLES / (2 * b.bands.len()) {
            return Err("pull exceeds mesh budget".into());
        }
        let angles: Vec<_> = [
            (-PI, -h, outer),
            (-h, 0., inner),
            (0., h, inner),
            (h, PI, outer),
        ]
        .into_iter()
        .flat_map(|(x, y, k)| (0..k).map(move |i| x + (y - x) * i as f64 / k as f64))
        .collect();
        let mut m = Mesh::default();
        let ring = |m: &mut Mesh, v: Rz| {
            let start = m.vertices.len() as u32;
            if v[0] == 0. {
                m.vertices.push([0., 0., v[1]]);
                return vec![start; count];
            }
            m.vertices.extend(angles.iter().map(|&x| self.point(v, x)));
            (start..start + count as u32).collect()
        };
        let start = b.bands[0].a;
        let first = ring(&mut m, start);
        let mut last = first.clone();
        for band in &b.bands {
            let change = (self.lift(band.b[1]) - self.lift(band.a[1])).abs();
            let rows = ((change * (1.5 * size + self.reach * h) / (2. * sag * inner as f64)).ceil()
                as usize)
                .max(1);
            if rows > (MAX_TRIANGLES - m.faces.len()) / (2 * count) {
                return Err("pull exceeds mesh budget".into());
            }
            for j in 1..=rows {
                let next = if j == rows && band.b == start {
                    first.clone()
                } else {
                    ring(
                        &mut m,
                        if j == rows {
                            band.b
                        } else {
                            band.at(j as f64 / rows as f64)
                        },
                    )
                };
                strip(&mut m, &last, &next);
                last = next;
            }
        }
        Ok(m)
    }
}
