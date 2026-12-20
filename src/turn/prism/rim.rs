//! Preserve a smoothly turned rim when an axial tool stays clear of the fillet.
use super::*;
use crate::mesh::{Mesh, Resolution};

impl Band {
    /// Follow the same meridian in either direction, from the supplied latitude.
    pub(crate) fn meridian(&self, [x, y, z]: Point, t: f64) -> Point {
        let [r, h] = self.at(if z == self.a[1] { t } else { 1. - t });
        let scale = r / x.hypot(y);
        [x * scale, y * scale, h]
    }

    pub(super) fn strip(
        &self,
        profile: &[f64],
        edge: Edge,
        samples: impl Iterator<Item = (usize, usize)> + Clone,
        mesh: &mut Mesh,
        mut vertex: impl FnMut(&mut Mesh, Point) -> u32,
    ) -> Result<()> {
        if mesh.faces.len() + 2 * (profile.len() - 1) * samples.clone().count() > 1_000_000 {
            return Err("prism mesh budget exceeded".into());
        }
        let reverse = (edge.a[2] - self.center.unwrap()[1]).abs() > EPS;
        let steps = profile.len() - 1;
        let mut prev: Vec<u32> = vec![];
        for (i, count) in samples {
            let start = edge.sample(i, count);
            let column: Vec<_> = (0..=steps)
                .map(|j| {
                    vertex(
                        mesh,
                        self.meridian(
                            start,
                            if reverse {
                                1. - profile[steps - j]
                            } else {
                                profile[j]
                            },
                        ),
                    )
                })
                .collect();
            for (a, b) in prev.windows(2).zip(column.windows(2)) {
                mesh.faces.extend([[a[0], b[0], b[1]], [b[1], a[1], a[0]]]);
            }
            prev = column;
        }
        Ok(())
    }
}
impl Boundary {
    // In the meridian plane the two errors add along the surface
    // normal. The radial contribution shrinks towards a horizontal face.
    pub(super) fn rim_grid(&self, q: Resolution) -> Result<(usize, Vec<f64>)> {
        let Some(b) = self
            .faces
            .iter()
            .filter_map(|f| f.bend.as_deref())
            .max_by(|a, b| a.a[0].max(a.b[0]).total_cmp(&b.a[0].max(b.b[0])))
        else {
            return Ok((0, vec![]));
        };
        let Some(sag) = q.chord else {
            let k = (q.radial / 8).max(3);
            return Ok((0, (0..=k).map(|i| i as f64 / k as f64).collect()));
        };
        let r = b.a[0].max(b.b[0]);
        let minor = norm(sub(b.a, b.center.unwrap()));
        let mut best = None;
        let quarter = TAU / 4.;
        for n in (q.for_radius(r).max(q.floor)..=512).step_by(4) {
            let loss = r * (1. - (TAU / 2. / n as f64).cos());
            if loss >= sag {
                continue;
            }
            let mut v = vec![0.];
            let mut a = 0.0_f64;
            while a < quarter && v.len() <= 128 {
                // The chord normal bisects its arc. Evaluate again at the
                // conservative midpoint, where the radial loss is smaller.
                let step = |t: f64| {
                    (2. * (1. - ((sag - loss * t.cos()) / minor).min(1.)).acos()).min(quarter / 2.)
                };
                a = (a + step(a + step(a) * 0.5)).min(quarter);
                v.push(a / quarter)
            }
            if a < quarter {
                continue;
            }
            let cost = n * v.len();
            let done = v.len() == 3;
            if best.as_ref().is_none_or(|(c, _, _)| cost < *c) {
                best = Some((cost, n, v));
            }
            if done {
                break;
            }
        }
        best.map(|(_, n, mut v)| {
            // Allowed spacings increase monotonically. Spread a short
            // final interval evenly over the rest once that fits.
            for i in 1..v.len() - 1 {
                v[i] = v[i].min(v[i - 1] + (1. - v[i - 1]) / (v.len() - i) as f64);
            }
            (n, v)
        })
        .ok_or_else(|| "round and prism exceed the chord sampling budget".into())
    }

    pub(super) fn coupling(&self, scales: &[(V, f64, bool)], sag: f64) -> (Option<f64>, f64) {
        // Keep near-tangent circles coupled. All concentric arcs safely
        // inside the smallest rim can share a second, coarser grid.
        let origin = [0.; 2];
        let stock = scales.iter().find(|v| v.0 == origin).map(|v| v.1);
        let linked = stock.is_some() && scales.iter().any(|v| v.0 != origin && Some(v.1) == stock);
        let bore = if !linked {
            let inner = self
                .faces
                .iter()
                .filter_map(|f| f.bend.as_deref())
                .map(|b| b.a[0].min(b.b[0]))
                .fold(f64::INFINITY, f64::min);
            let limit = inner - sag;
            let radius = self
                .faces
                .iter()
                .flat_map(|f| f.rings.iter().flatten())
                .filter(|e| e.center == origin && e.angle != 0.)
                .map(|e| norm(xy(e.a)))
                .filter(|&r| r < inner - EPS)
                .fold(0., f64::max);
            if radius < limit {
                radius + EPS
            } else {
                0.
            }
        } else {
            0.
        };

        (stock, bore)
    }
}
