//! Choose one angular count and separate axial counts for each smooth band.
use super::*;

struct Band {
    start: f64,
    end: f64,
    major: f64,
    minor: f64,
    aspect: f64,
    rotation: f64,
    bow: f64,
    drift: f64,
}
impl Band {
    fn divisions(&self, angle: f64, sag: f64, limit: usize) -> Option<usize> {
        let arc = self.major * angle * angle / 8.;
        let axial =
            self.bow + self.major * self.rotation.powi(2) / 8. + self.drift * self.rotation / 4.;
        let mixed = (self.minor * self.rotation - self.drift) * angle / 8.;
        // A narrow rotating section can gain a great deal of volume
        // within the requested distance. Limit the extra area of the
        // diagonal to the area loss of the coarsest allowed polygon.
        let step = TAU / 12.;
        let loss = 1. - step.sin() / step;
        let turn = step.min(2. * loss / (self.aspect * (angle / 2.).tan()));
        let fits = |count: usize| {
            let k = count as f64;
            let rise = axial / (k * k);
            let cross = mixed / k;
            // For corner weights u,v the squared phase spreads contribute
            // 4*(rise*u*(1-u) + arc*v*(1-v) - 2*cross*u*v). The diagonal
            // opposes the twist. Drop cancellation if its sign is uncertain.
            let error = if cross <= 0. {
                rise + arc - 2. * cross
            } else if cross >= arc.min(rise) {
                rise.max(arc)
            } else {
                (rise + arc - 2. * cross) / (1. - cross * cross / (arc * rise))
            };
            self.rotation <= turn * k && error <= sag
        };
        if limit == 0 || arc > sag || !fits(limit) {
            return None;
        }
        let (mut lo, mut hi) = (0, limit);
        while hi - lo > 1 {
            let mid = (hi + lo) / 2;
            if fits(mid) {
                hi = mid
            } else {
                lo = mid
            }
        }
        Some(hi)
    }
}
impl Sweep {
    pub(crate) fn by_chord(&self, sag: f64) -> Result<Mesh> {
        self.check()?;

        let height = self.height.mm();
        let levels = self.levels();
        let circular = self.radii[0] == self.radii[1] && self.tip[0] == self.tip[1];
        let bands: Vec<_> = levels
            .windows(2)
            .map(|p| {
                let (start, end) = (p[0], p[1]);
                let [a, b] = self.section(start);
                let [c, d] = self.section(end);
                let dt = (end - start) / height;
                // Split an ellipse into two counter-rotating circles of
                // radii (a+b)/2 and (a-b)/2. Weight the first phase by its
                // radius. Bound the residual drift of the second circle.
                let (m, n) = ((a + b) * 0.5, (c + d) * 0.5);
                let (u, v) = ((a - b) * 0.5, (c - d) * 0.5);
                let e = u.abs().max(v.abs());
                Band {
                    start,
                    end,
                    major: m.max(n) + e,
                    minor: m.max(n) - e,
                    aspect: (a.max(b) / a.min(b)).max(c.max(d) / c.min(d)),
                    rotation: if circular {
                        0.
                    } else {
                        dt * f64::from(self.twist).to_radians().abs()
                    },
                    bow: self.bow.mm().abs() * dt * dt,
                    drift: if self.twist == 0 {
                        // The same phase tracks both radii when a section
                        // scales uniformly. Only a change in ratio matters.
                        (a * d - b * c).abs() / (a + b).min(c + d)
                    } else {
                        (u - v).abs() + (m - n).abs() * (u.abs() / m).max(v.abs() / n)
                    },
                }
            })
            .collect();
        let mut best = None;
        // Two triangles per vertex minus four for both caps together.
        let mut limit = crate::mesh::MAX_TRIANGLES / 2 + 1;
        for n in (12..=512).step_by(4) {
            let mut remaining = (limit - 1) / n;
            if remaining <= bands.len() {
                break;
            }
            remaining -= 1;
            let mut counts = [0; 4];
            for (i, b) in bands.iter().enumerate() {
                let Some(k) = b.divisions(TAU / n as f64, sag, remaining) else {
                    break;
                };
                counts[i] = k;
                remaining -= k;
            }
            if counts[bands.len() - 1] != 0 {
                limit = n * (1 + counts.iter().sum::<usize>());
                best = Some((n, counts));
            }
        }
        let (n, counts) =
            best.ok_or("sweep chord target exceeds the segment or triangle budget")?;
        let mut z = vec![0.];
        for (band, k) in bands.iter().zip(counts) {
            z.extend((1..k).map(|i| band.start + (band.end - band.start) * (i as f64 / k as f64)));
            z.push(band.end);
        }
        if circular {
            Self {
                twist: 0,
                ..self.clone()
            }
            .strips(n, &z)
        } else {
            self.strips(n, &z)
        }
    }
}
