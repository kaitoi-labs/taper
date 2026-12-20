//! A round-ended plate meets an ordered chain of turned surfaces.
//! One clipped meridian drives volume, the mesh seam and the CAD trim.
use super::*;
use crate::design::Point;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Pad {
    pub wall: f64,
    pub r: f64,
    pub bore: f64,
    pub x: f64,
    pub low: f64,
    pub high: f64,
}
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Mount {
    pub pad: Pad,
    pub first: usize,
    pub contact: Vec<Contact>,
    pub drill: Option<(usize, Pattern)>,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Contact {
    pub band: Band,
    pub start: f64,
    pub end: f64,
}
impl Band {
    fn phase(self, z: f64) -> f64 {
        if self.a[1] == self.b[1] {
            return if self.a[0] > self.b[0] { 0. } else { 1. };
        }
        if self.center.is_none() {
            return (z - self.a[1]) / (self.b[1] - self.a[1]);
        }
        let (mut l, mut h) = (0., 1.);
        for _ in 0..52 {
            let t = (l + h) * 0.5;
            if (self.at(t)[1] < z) == (self.a[1] < self.b[1]) {
                l = t;
            } else {
                h = t;
            }
        }
        (l + h) * 0.5
    }
}
impl Contact {
    pub fn at(self, u: f64) -> Rz {
        self.band.at(self.start + u * (self.end - self.start))
    }
    pub fn root(self, u: f64, y: f64) -> Point {
        let [r, z] = self.at(u);
        [axial(r, y), y, z]
    }
}
fn axial(r: f64, y: f64) -> f64 {
    ((r - y) * (r + y)).max(0.).sqrt()
}

impl Mount {
    pub(crate) fn straight(pad: Pad) -> Self {
        let band = Band {
            a: [pad.wall, pad.low],
            b: [pad.wall, pad.high],
            center: None,
        };
        Self {
            pad,
            first: 0,
            drill: None,
            contact: vec![Contact {
                band,
                start: 0.,
                end: 1.,
            }],
        }
    }
    pub(super) fn attach(
        args: [Length; 5],
        bands: &[Band],
        pattern: Option<&Pattern>,
    ) -> Result<Box<Self>> {
        let [x, z, w, t, d] = args.map(Length::mm);
        let (r, bore, low, high) = (w / 2., d / 2., z - t / 2., z + t / 2.);
        if t < 0.001 || r < 0.001 || d < 0. || bore >= r - 0.001 {
            return Err("joinPad needs positive thickness and width and a narrower bore".into());
        }
        // A simple section cannot exchange the order of two rising
        // boundaries without crossing. Check for overhangs at every join.
        let (first, _) = bands
            .iter()
            .enumerate()
            .filter(|(_, b)| b.a[1] < low - 0.001 && b.b[1] > low + 0.001)
            .max_by(|(_, a), (_, b)| a.at(a.phase(low))[0].total_cmp(&b.at(b.phase(low))[0]))
            .ok_or("joinPad lower edge must meet an exterior wall away from a seam")?;
        let mut contact = Vec::new();
        let mut wall = f64::INFINITY;
        for (i, &band) in bands.iter().enumerate().skip(first) {
            if band.a[1] >= band.b[1] || (band.b[1] - high).abs() <= 0.001 {
                return Err(
                    "joinPad needs a continuous rising wall with clearance at both ends".into(),
                );
            }
            let span = Contact {
                band,
                start: if i == first { band.phase(low) } else { 0. },
                end: if band.b[1] > high {
                    band.phase(high)
                } else {
                    1.
                },
            };
            let radii = [span.at(0.)[0], span.at(1.)[0]];
            wall = wall.min(radii[0].min(radii[1]));
            if r >= wall - 0.001 || x - bore <= radii[0].max(radii[1]) + 0.001 {
                return Err("joinPad must clear the wall across its full height and width".into());
            }
            contact.push(span);
            if band.b[1] > high {
                break;
            }
        }
        if bands[first + contact.len() - 1].b[1] <= high {
            return Err("joinPad extends beyond the profile".into());
        }
        for (i, &b) in bands.iter().enumerate() {
            if (first..first + contact.len()).contains(&i)
                || b.a[1].min(b.b[1]) > high
                || b.a[1].max(b.b[1]) < low
            {
                continue;
            }
            let h = b.a[1].clamp(low, high);
            let outer = contact
                .iter()
                .find(|c| c.band.a[1] <= h && c.band.b[1] >= h)
                .unwrap()
                .band;
            if b.at(b.phase(h))[0] >= outer.at(outer.phase(h))[0] {
                return Err("joinPad would cross an overhang".into());
            }
        }
        let pad = Pad {
            wall,
            r,
            bore,
            x,
            low,
            high,
        };
        let drill = pattern.map(|p| pad.ports(p, bands)).transpose()?;
        Ok(Box::new(Self {
            pad,
            first,
            contact,
            drill,
        }))
    }
    pub fn trimmed(&self) -> bool {
        self.drill.is_some() || self.contact.iter().any(|s| s.band.a[0] != s.band.b[0])
    }
    pub fn cuts(&self) -> &[Cut] {
        self.drill.as_ref().map_or(&[], |(_, p)| &p.cuts)
    }
    pub(super) fn volume(&self, bands: &[Band]) -> f64 {
        let Pad { x, r, bore, .. } = self.pad;
        let area = |w: f64| {
            2. * x * r - (r * axial(w, r) + w * w * (r / w).asin())
                + PI * (r * r / 2. - bore * bore)
        };
        if !self.trimmed() {
            return area(self.pad.wall) * (self.pad.high - self.pad.low);
        }
        let mut v = self
            .contact
            .iter()
            .map(|s| {
                let [w, z] = s.at(0.);
                if w == s.at(1.)[0] {
                    return area(w) * (s.at(1.)[1] - z);
                }
                let b = s.band;
                integrate(s.start, s.end, |u| {
                    let dz = b.center.map_or(b.b[1] - b.a[1], |[_, h]| {
                        let (sn, cs) = (u * PI / 2.).sin_cos();
                        ((b.b[1] - h) * cs - (b.a[1] - h) * sn) * PI / 2.
                    });
                    area(b.at(u)[0]) * dz
                })
            })
            .sum::<f64>();
        if let Some((i, p)) = &self.drill {
            for c in &p.cuts {
                let a = c.diameter.mm() / 2.;
                // Integrate X thickness over the circular drill section.
                let slice = |w: f64, y: f64| y * axial(w, y) + w * w * (y / w).asin();
                let section = |u: f64| {
                    let y = a * u.cos();
                    let h = c.z.mm() + a * u.sin();
                    y * (2. * x * y + slice(r, y) - slice(bands[*i].radius(h), y))
                };
                v -= integrate(-PI / 2., 0., section) + integrate(0., PI / 2., section);
            }
        }
        v
    }
}
impl Pad {
    fn ports(self, p: &Pattern, bands: &[Band]) -> Result<(usize, Pattern)> {
        if p.count != 1
            || p.degrees != 0
            || p.join.is_some()
            || p.slot.is_some()
            || p.relief.is_some()
            || p.cuts.is_empty()
            || p.cuts.len() > radial::MAX_CUTS
            || self.bore > 0.
        {
            return Err("for through cuts use a solid pad and radial(1,0deg) with straight, separated holes".into());
        }
        let mut pattern = p.clone();
        pattern.cuts.sort_by_key(|c| c.z);
        let mut prev = self.low;
        for c in &pattern.cuts {
            let a = c.diameter.mm() / 2.;
            let z = c.z.mm();
            if a < 0.001
                || a >= self.r - 0.001
                || c.tilt != 0
                || c.offset.mm() != 0.
                || z - a <= prev + 0.001
                || z + a >= self.high - 0.001
            {
                return Err(
                    "through cuts must be centered on the pad, separated and clear of its faces"
                        .into(),
                );
            }
            prev = z + a;
        }
        let i = bands
            .iter()
            .enumerate()
            .filter(|(_, b)| b.b[1] < self.low && b.a[1] > self.high)
            .max_by(|(_, a), (_, b)| {
                a.at(a.phase(self.low))[0].total_cmp(&b.at(b.phase(self.low))[0])
            })
            .map(|(i, _)| i)
            .ok_or("through cuts require a continuous cavity behind the pad")?;
        let b = bands[i];
        // A second, interrupted cavity must not be skipped in favour
        // of a deeper continuous one. Only the first exit is supported.
        for (j, &other) in bands.iter().enumerate() {
            if j != i
                && other.a[1] > other.b[1]
                && other.a[1] >= self.low
                && other.b[1] <= self.high
            {
                let h = other.a[1].min(self.high);
                if other.at(other.phase(h))[0] > b.at(b.phase(h))[0] {
                    return Err("through cuts would cross multiple walls".into());
                }
            }
        }
        if b.center.is_some()
            || pattern
                .cuts
                .iter()
                .any(|c| c.diameter.mm() / 2. >= b.a[0].min(b.b[0]) - 0.001)
        {
            return Err(
                "through cuts require clearance inside a straight or conical cavity".into(),
            );
        }
        Ok((i, pattern))
    }
    pub fn port(self, inner: Option<Band>, y: f64, z: f64) -> Point {
        [
            inner.map_or_else(|| self.x + axial(self.r, y), |b| axial(b.radius(z), y)),
            y,
            z,
        ]
    }
}
