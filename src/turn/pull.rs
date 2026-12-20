//! Form a sector of a straight-sided revolution. For a fixed angle the
//! height map is strictly increasing and every point at the same height
//! has the same radial shift. A simple section therefore stays simple.
use super::*;
use crate::design::Point;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pull {
    pub direction: f64,
    pub half: f64,
    from: f64,
    to: f64,
    pub(super) reach: f64,
    pub(super) drop: f64,
}
impl Body {
    pub fn pull(&self) -> Option<(f64, f64, [f64; 4])> {
        self.pull.as_deref().map(|p| {
            (
                p.direction.to_degrees(),
                p.half.to_degrees(),
                [p.from, p.to, p.reach, p.drop],
            )
        })
    }
    pub(super) fn deform(&mut self, [direction, half]: [i16; 2], dims: [Length; 4]) -> Result<()> {
        self.plain_section()
            .map_err(|_| "pull needs a plain revolve profile without additional operations")?;
        let [from, to, reach, drop] = dims.map(Length::mm);
        let height = self.bands.iter().map(|b| b.a[1]).fold(0., f64::max);
        if !(1..=90).contains(&half)
            || from < 0.
            || to > height
            || reach < 0.001
            || drop < 0.
            || to - from - drop < 0.001
            || self
                .bands
                .iter()
                .any(|b| (b.a[0] == 0. || b.b[0] == 0.) && b.a[1] > from)
        {
            return Err("pull needs 1..90deg half-width, start above both axis caps, positive reach, and 0 <= drop < end - start within the profile".into());
        }
        let p = Pull {
            direction: f64::from(direction).to_radians(),
            half: f64::from(half).to_radians(),
            from,
            to,
            reach,
            drop,
        };
        // Split once at the changes of slope. Each band is now ruled.
        for z in [from, to] {
            let mut split = vec![];
            for mut b in self.bands.drain(..) {
                if (b.a[1] - z) * (b.b[1] - z) < 0. {
                    let [r, _] = b.at((z - b.a[1]) / (b.b[1] - b.a[1]));
                    let mid = [r, z];
                    if [b.a, b.b].iter().any(|v| (v[0] - r).hypot(v[1] - z) < 1e-5) {
                        return Err("pull boundary too close to a profile vertex".into());
                    }
                    split.push(Band { b: mid, ..b });
                    b.a = mid;
                }
                split.push(b)
            }
            self.bands = split;
        }
        // Band::volume is for a full turn. Average its degree-nine
        // integrand over the two identical halves, leaving the rest alone.
        self.volume += (integrate(0., p.half, |angle| {
            self.bands
                .iter()
                .map(|b| {
                    Band {
                        a: p.rz(b.a, angle),
                        b: p.rz(b.b, angle),
                        center: None,
                    }
                    .volume()
                })
                .sum::<f64>()
        }) - self.volume * p.half)
            / PI;
        self.radius = self
            .bands
            .iter()
            .map(|b| p.rz(b.a, 0.)[0])
            .fold(0., f64::max);
        self.pull = Some(Box::new(p));
        Ok(())
    }
}
impl Pull {
    pub(crate) fn end(&self) -> f64 {
        self.to
    }
    pub(crate) fn lift(&self, z: f64) -> f64 {
        ((z - self.from) / (self.to - self.from)).clamp(0., 1.)
    }
    fn rz(&self, [r, z]: Rz, angle: f64) -> Rz {
        let t = (1. - angle.abs() / self.half).max(0.);
        let a = self.lift(z) * t * t * (3. - 2. * t);
        [r + self.reach * a, z - self.drop * a]
    }
    pub fn point(&self, v: Rz, angle: f64) -> Point {
        let [r, z] = self.rz(v, angle);
        let (s, c) = (self.direction + angle).sin_cos();
        [r * c, r * s, z]
    }
}
