//! Reduce the section count of free rounds in adaptive assemblies.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Round {
    pub(super) steps: usize,
    scale: f64,
}

impl Round {
    pub(super) fn at(self, b: &Band, j: usize) -> Rz {
        if j == self.steps {
            return b.b;
        }
        let p = b.at(j as f64 / self.steps as f64);
        match b.center {
            Some(c) if self.scale != 1. => {
                std::array::from_fn(|i| c[i] + (p[i] - c[i]) * self.scale)
            }
            _ => p,
        }
    }
}

impl Body {
    // Every rounded section is orthogonal before rounding. The rectangle
    // between its tangent points identifies one quarter arc, including
    // both ends. Its normal is radial about the arc center at any density.
    pub(crate) fn shade_rounds(&self, positions: &[Point], normals: &mut [Point]) {
        if (!self.untrimmed() && self.boundary.is_none())
            || self.bands.iter().all(|b| b.center.is_none())
        {
            return;
        }
        for (&[x, y, z], normal) in positions.iter().zip(normals) {
            let r = x.hypot(y);
            for b in &self.bands {
                let Some(c) = b.center else { continue };
                if [r, z]
                    .iter()
                    .enumerate()
                    .any(|(i, &v)| v < b.a[i].min(b.b[i]) - 1e-8 || v > b.a[i].max(b.b[i]) + 1e-8)
                {
                    continue;
                }
                let [u, v] = sub([r, z], c);
                let a = sub(b.a, c);
                let d = sub(b.b, c);
                let scale = cross(a, d).signum() / u.hypot(v);
                *normal = [x / r * u * scale, y / r * u * scale, v * scale];
                break;
            }
        }
    }

    fn balanced(&self, n: usize, sag: f64, loss: f64, min: usize) -> Option<Round> {
        if sag <= loss || !self.untrimmed() {
            return None;
        }
        // The two end chords join an exact tangent point to a scaled
        // interior sample. Their distance to the center is the altitude
        // of this triangle. Chords between scaled points lie farther out.
        // A revolution uses one common edge radius. The rings move
        // towards the axis between meridians, adding to the inward
        // error on an outside roll and to the outward error on a bore.
        let first = self.bands.iter().find(|b| b.center.is_some())?;
        let [x, y] = sub(first.a, first.center?);
        let radius = x.hypot(y);
        let bore = self
            .bands
            .iter()
            .any(|b| b.center.is_some_and(|c| b.a[0].min(b.b[0]) < c[0]));
        let outward = if bore { sag - loss } else { sag };
        let inward = sag - loss;
        let limit = first.samples(Some(inward), 65).max(min).min(65);
        let steps = (2..limit.min(n / 4 + 1)).find(|&k| {
            let s = sector_scale(k);
            let (sin, cos) = (HALF / k as f64).sin_cos();
            let altitude = s * sin / (s * sin).hypot(1. - s * cos);
            // Two chords share only one lifted point. Keep the stricter
            // displacement limit for very small contact details.
            let allowed = if k == 2 { inward * 0.25 } else { outward };
            radius * (1. - altitude) <= inward && radius * (s - 1.) <= allowed
        })?;
        let scale = sector_scale(steps);
        let rounded = Round { steps, scale };
        // Equal sector area need not give equal volume. Check the
        // actual frusta including angular loss before accepting.
        let mut sum = 0.;
        for b in &self.bands {
            if b.center.is_none() {
                sum += b.volume();
                continue;
            };
            let mut prev = b.a;
            for i in 1..=steps {
                let next = rounded.at(b, i);
                let [r, z] = prev;
                let [s, w] = next;
                sum += (w - z) * (r * r + r * s + s * s) * (PI / 3.);
                prev = next;
            }
        }
        let angle = TAU / n as f64;
        ((sum / self.volume * (angle.sin() / angle) - 1.).abs() < 0.005).then_some(rounded)
    }

    pub(super) fn assembly_steps(
        &self,
        weight: f64,
        n: usize,
        sag: f64,
    ) -> impl Fn(&Band) -> Round + use<> {
        let angle = TAU / n as f64;
        let left = 0.005 - angle * angle / 6.;
        let min = (weight / left).sqrt().ceil() as usize;
        let loss = 1. - (PI / n as f64).cos();
        let reduced = self.balanced(n, sag, self.radius * loss, min);
        move |b| match b.center {
            None => Round::inscribed(1),
            Some(_) => reduced.unwrap_or_else(|| {
                Round::inscribed(b.samples(Some(b.budget(sag, loss)), 65).max(min))
            }),
        }
    }
}
impl Round {
    pub(super) fn inscribed(steps: usize) -> Self {
        Self { steps, scale: 1. }
    }
}
