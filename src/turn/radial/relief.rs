//! Sweep an alternate section over part of each sector. Both delivery paths
//! consume the same split bands and the same planar side boundaries.
use super::*;

impl Patch {
    pub(super) fn swept(self, beta: f64, u: f64, v: f64, rotate: impl FnOnce(f64) -> f64) -> Point {
        let at = |b: Band| if v == 1. { b.b } else { b.at(v) };
        let ([r, z], angle) = match self {
            Sweep(b, [a, end]) => (at(b), a + (end - a) * u),
            Skin(b, None) => (at(b), beta * u),
            Web(top, seat, a) => {
                let (t, b) = (at(top), at(seat));
                (std::array::from_fn(|i| t[i] * (1. - u) + b[i] * u), a)
            }
            _ => unreachable!("expected a surface of the angular profile"),
        };
        let (s, c) = rotate(angle).sin_cos();
        [r * c, r * s, z]
    }
}

impl Network {
    pub(crate) fn placed(&self, s: Sector, p: Patch, beta: f64, u: f64, v: f64) -> Point {
        if self.pattern.relief.is_none() {
            return s.map(p.point(beta, u, v));
        }
        // Neighboring sweeps may reach a seam from different sector origins.
        // Pitches, half-spans and arc midpoints lie on this exact angular grid.
        // Resolve those anchors before evaluating sine and cosine, including
        // across zero. Interior samples retain their requested spacing.
        p.swept(beta, u, v, |a| {
            let angle = s.phase + if s.reflected { -a } else { a };
            let scale = 4. * f64::from(self.pattern.count);
            let t = angle.to_degrees() * scale;
            if (t - t.round()).abs() < 1e-8 {
                (t.round().rem_euclid(360. * scale) / scale).to_radians()
            } else {
                angle
            }
        })
    }

    pub(crate) fn half_span(&self) -> Option<f64> {
        self.pattern
            .relief
            .as_ref()
            .map(|r| f64::from(r.span).to_radians() / 2.)
    }
    pub(crate) fn outer_radius(&self, stock: f64) -> f64 {
        self.patches.iter().fold(stock, |r, p| match p {
            Sweep(b, _) => r.max(b.a[0]).max(b.b[0]),
            _ => r,
        })
    }
}

impl Pattern {
    pub(super) fn relieve(self, bands: &[Band], volume: &mut f64) -> Result<Network> {
        if self.join.is_some()
            || self.slot.is_some()
            || !self.cuts.is_empty()
            || bands.iter().any(|b| b.center.is_some())
        {
            return Err(
                "relief requires an unrounded section without other radial operations".into(),
            );
        }
        let r = self.relief.as_ref().unwrap();
        let [lo, hi, d, ramp] = [r.start, r.end, r.depth, r.ramp].map(Length::mm);
        let beta = PI / f64::from(self.count);
        let a = f64::from(r.span).to_radians() / 2.;
        if !(a > 0. && a + 1e-9 < beta) {
            return Err(
                "relief span must be positive and smaller than the angle between axes".into(),
            );
        }
        if ramp < CLEAR || r.end.nm() - r.start.nm() < 2 * r.ramp.nm() + 1000 || d.abs() < CLEAR {
            return Err("relief requires two positive ramps, a plateau and nonzero depth of at least 0.001 mm each".into());
        }
        // An overhang may hide only part of the interval. Check the
        // entire sweep before selecting the sole outward-facing band.
        let mut hosts = bands
            .iter()
            .filter(|b| b.a[1] < b.b[1] && b.a[1] < hi && lo < b.b[1]);
        let host = *hosts
            .next()
            .filter(|b| b.a[1] <= lo && b.b[1] >= hi)
            .ok_or("relief must stay on one upward outer band")?;
        if hosts.next().is_some() {
            return Err("ambiguous relief on multiple outer bands".into());
        }
        let at = |z: f64, depth: f64| [host.radius(z) + depth, z];
        let line = |a, b| Band { a, b, center: None };
        let seat = line(
            if lo == host.a[1] { host.a } else { at(lo, 0.) },
            if hi == host.b[1] { host.b } else { at(hi, 0.) },
        );
        let top = line(at(lo + ramp, d), at(hi - ramp, d));
        if top.a[0].min(top.b[0]) < CLEAR {
            return Err("relief must clear the axis".into());
        }
        let mut patches = vec![];
        let mut profile = vec![bands[0].a];
        let mut delta = -seat.volume();
        for &b in bands {
            if b != host {
                patches.push(Skin(b, None));
                profile.push(b.b);
                continue;
            }
            let ends = [line(b.a, seat.a), line(seat.b, b.b)];
            if ends.iter().any(|e| e.a != e.b && e.b[1] - e.a[1] < CLEAR) {
                return Err("relief leaves an axial sliver below 0.001 mm".into());
            }
            if b.a != seat.a {
                patches.push(Skin(ends[0], None));
                profile.push(seat.a);
            }
            // The plateau and its seat bound a single planar quadrilateral.
            // Keeping the two runs intact avoids hidden internal edges.
            patches.push(Web(top, seat, a));
            patches.push(Sweep(seat, [a, beta]));
            for band in [line(seat.a, top.a), top, line(top.b, seat.b)] {
                profile.push(band.b);
                patches.push(Sweep(band, [0., a]));
                delta += band.volume();
            }
            if b.b != seat.b {
                patches.push(Skin(ends[1], None));
                profile.push(b.b);
            }
        }
        if profile.first() == profile.last() {
            profile.pop();
        }
        validate(&profile, 0.).map_err(|e| format!("relief: {e}"))?;
        *volume += delta * a / beta;
        Ok(Network {
            pattern: self,
            patches,
            split: None,
            beta,
        })
    }
}
