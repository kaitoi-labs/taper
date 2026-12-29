//! Elliptical sections normal to an ellipse or cubic path. Trim both ends on the
//! supporting bands. The contact parameter is shared by both outputs.
use super::*;
use crate::design::Point;
use std::f64::consts::FRAC_PI_2 as HALF;
#[derive(Debug, Clone, Copy, PartialEq)]
enum Support {
    Plane,
    Cylinder,
    Bands([Band; 2]),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Tube {
    pub x: f64,
    pub z: f64,
    pub rx: f64,
    pub rz: f64,
    pub r: f64,
    pub wall: f64,
    support: Support,
    pub(crate) curve: Option<Curve>,
}
impl Tube {
    pub(crate) fn on_profile(&self) -> bool {
        matches!(self.support, Support::Bands(_))
    }
    pub(crate) fn profile_arc(&self) -> bool {
        self.curve.is_none() && self.on_profile()
    }
    pub(crate) fn symmetric(&self) -> bool {
        self.curve.is_none() && !self.on_profile()
    }
    // Sampling scale of the outer parallel curve of the ellipse.
    pub(crate) fn bend_scale(&self) -> f64 {
        let major = self.rx.max(self.rz);
        major + self.r * (major / self.rx.min(self.rz)).powi(2)
    }
    pub fn dimensions(self) -> [f64; 5] {
        [self.x, self.z, self.rx, self.rz, self.r * 2.]
    }
    pub(super) fn attach(
        args: [Length; 5],
        wall: f64,
        bands: &[Band],
    ) -> Result<([usize; 2], Self)> {
        let anchors = |reason: String| {
            let [x, z, rx, rz, diameter] = args.map(Length::mm);
            let mut hint = format!("{reason}. Both tip centers have x={x} mm. The reach rx={rx} mm leaves the centers fixed");
            for h in [z - rz, z + rz] {
                // Report actual surface intersections at each center, not
                // a promised fitting range for the entire round section.
                let radii = bands
                    .iter()
                    .filter(|b| {
                        b.center.is_none() && b.a[1].min(b.b[1]) < h && h < b.a[1].max(b.b[1])
                    })
                    .map(|b| format!("{:.3}", b.radius(h)))
                    .take(4)
                    .collect::<Vec<_>>();
                if !radii.is_empty() {
                    hint.push_str(&format!(
                        ". At z={h} mm straight profile radii include {} mm",
                        radii.join(", ")
                    ));
                }
            }
            if rx > 0. && diameter > 0. {
                hint.push_str(&format!(
                    ". Outermost grip X = x + rx + diameter/2 = {} mm",
                    x + rx + diameter / 2.
                ));
            }
            hint
        };
        let mut tube = Self::arc(args, wall, false).map_err(anchors)?;
        let lo = tube.z - tube.rz - tube.r;
        let hi = tube.z + tube.rz + tube.r;
        if let Ok(i) = Self::mount(bands, tube.x, lo, hi) {
            // Arcs on smaller bands use the existing profile contact checks.
            if !bands[i].conical() && bands[i].a[0] == wall {
                return Ok(([i; 2], tube));
            }
        }
        let ids = tube.contacts(bands).map_err(anchors)?;
        tube.support = Support::Bands(ids.map(|i| bands[i]));
        Ok((ids, tube))
    }
    pub(super) fn arc(args: [Length; 5], wall: f64, flat: bool) -> Result<Self> {
        let [x, z, rx, rz, d] = args.map(Length::mm);
        let r = d / 2.;
        let min = rx.min(rz);
        if r < 0.001 || min <= 0. || rx.max(rz) > min * 3. || r >= min * min / rx.max(rz) - 0.001 {
            return Err("joinArc requires positive radii within 3:1 and a tube radius below the minimum bend radius".into());
        }
        if x <= 0. || (if flat { x } else { x.hypot(r) }) >= wall - 0.001 {
            return Err(format!(
                "joinArc cannot embed both ends. Set x inside the wall material at both tips (outer limit {wall} mm)"
            ));
        }
        if x + rx - r <= wall + 0.001 {
            return Err(format!(
                "joinArc needs more reach. The inner edge at {} mm must clear the wall at {wall} mm",
                x + rx - r
            ));
        }
        let tube = Self {
            x,
            z,
            rx,
            rz,
            r,
            wall,
            support: if flat {
                Support::Plane
            } else {
                Support::Cylinder
            },
            curve: None,
        };
        Ok(tube)
    }
    // The outward straight band must support the whole bend. A wider
    // shoulder outside this interval does not change the contact radius.
    fn mount(bands: &[Band], x: f64, lo: f64, hi: f64) -> Result<usize> {
        let index = bands
            .iter()
            .position(|b| {
                b.center.is_none()
                    && b.a[0].max(b.b[0]) > x
                    && b.a[1] + 0.001 < lo
                    && b.b[1] - 0.001 > hi
            })
            .ok_or(
                "attachment needs one continuous straight outer profile over the full height of the bend",
            )?;
        for (i, b) in bands.iter().enumerate() {
            if index != i
                && b.a[1].max(b.b[1]) >= lo
                && b.a[1].min(b.b[1]) <= hi
                && b.a[0].max(b.b[0]) >= x - 0.001
            {
                return Err(
                    "attachment ends reach another surface, move x outward or increase wall thickness"
                        .into(),
                );
            }
        }
        Ok(index)
    }
    // An arc clears every possible band while its innermost offset
    // lies beyond the stock radius. Check only the two remaining spans.
    fn contacts(self, bands: &[Band]) -> Result<[usize; 2]> {
        let gate = self.end(-self.r, 0., 1.);
        let near = self.point(gate, -self.r, 0.)[2] - self.z;
        let far = self.rz + self.r;
        let side = |sign: f64| -> Result<usize> {
            let a = self.z + sign * near;
            let b = self.z + sign * far;
            let (lo, hi) = (a.min(b) - 0.001, a.max(b) + 0.001);
            let mut found = None;
            for (i, &band) in bands.iter().enumerate() {
                let [[x, z], [u, w]] = [band.a, band.b];
                if w.max(z) < lo || w.min(z) > hi {
                    continue;
                }
                let range = if z == w || band.center.is_some() {
                    x.max(u)
                } else {
                    let at = |h: f64| band.radius(h.clamp(z.min(w), z.max(w)));
                    at(lo).max(at(hi))
                };
                if range < self.x - 0.001 {
                    continue;
                }
                if found.is_some() || band.center.is_some() || z >= lo || w <= hi {
                    return Err(format!("joinArc needs a single exterior band from {lo:.3} to {hi:.3} mm with no inner wall contact"));
                }
                let r0 = band.radius(b);
                let r1 = band.radius(b - sign * 2. * self.r);
                if r0.min(r1) <= self.x.hypot(self.r) + 0.001 {
                    return Err(
                        "joinArc endpoint is not fully embedded in the selected band".into(),
                    );
                }
                // Along each ray, the offset ellipse has the same tangent
                // direction as its spine. Require radial clearance to
                // increase strictly from the buried end to the gate.
                let slope = (u - x) / (w - z);
                if self.x / self.x.hypot(self.r) + sign * slope * self.rz / self.rx / gate.tan()
                    <= 1e-4
                {
                    return Err("joinArc meets a wall too steeply for a unique contact".into());
                }
                found = Some(i);
            }
            found.ok_or_else(|| "joinArc endpoint misses the wall".into())
        };
        Ok([side(-1.)?, side(1.)?])
    }
    pub(super) fn path(
        coords: [Length; 8],
        d: [Length; 3],
        bands: &[Band],
    ) -> Result<([usize; 2], Self)> {
        let p = std::array::from_fn(|i| [coords[2 * i].mm(), coords[2 * i + 1].mm()]);
        let [r, start, end] = d.map(|v| v.mm() / 2.);
        let [[x0, z0], [x1, z1], [x2, z2], [x3, z3]] = p;
        let x = x0.min(x3);
        let depth = start.max(end);
        if r.min(start).min(end) < 0.001 || x <= 0. || z1 != z0 || z2 != z3 || z3 - z0 <= 2. * depth
        {
            return Err("joinPath needs rising anchors embedded in the wall, outward horizontal tangents and positive section dimensions".into());
        }
        let index = Self::mount(bands, x, z0 - depth, z3 + depth)?;
        let band = bands[index];
        let bottom = band.radius(z0 - depth);
        let top = band.radius(z3 + depth);
        let wall = bottom.max(top);
        let seats = |x: f64, z: f64, h: f64| {
            x.hypot(r) < band.radius(z - h).min(band.radius(z + h)) - 0.001
        };
        if bottom.min(top) <= r + 0.001
            || !seats(x0, z0, start)
            || !seats(x3, z3, end)
            || x1 <= wall
            || x2 <= wall
        {
            return Err("joinPath needs both anchors fully inside the local wall and both controls outside it".into());
        }
        let curve = Curve { p, start, end };
        let tube = Self {
            x,
            z: (z0 + z3) / 2.,
            rx: x1.max(x2) - x + depth,
            rz: (z3 - z0) / 2.,
            r,
            wall,
            support: if band.conical() {
                Support::Bands([band; 2])
            } else {
                Support::Cylinder
            },
            curve: Some(curve),
        };
        // Keep both offsets regular and their contacts on opposite
        // arms of the bend. A folded sweep has no unique trim.
        if tube.point(0., -r, 0.)[0] <= wall + 0.001 || !curve.regular(top, bottom, r) {
            return Err(
                "joinPath leaves insufficient clearance or folds the section at a tight bend"
                    .into(),
            );
        }
        Ok(([index; 2], tube))
    }
    // In-plane normal offset q, transverse offset y.
    pub fn point(self, t: f64, q: f64, y: f64) -> Point {
        if let Some(curve) = self.curve {
            let v = curve.sample((t + HALF) / PI);
            let d = q / self.r * v.depth / v.speed;
            return [v.x + d * v.dz, y, v.z - d * v.dx];
        }
        let (s, c) = t.sin_cos();
        let speed = (self.rx * s).hypot(self.rz * c);
        [
            self.x + self.rx * c + q * (self.rz * c / speed),
            y,
            self.z + self.rz * s + q * (self.rx * s / speed),
        ]
    }
    pub fn ends(self, q: f64, y: f64) -> [f64; 2] {
        let hi = self.end(q, y, 1.);
        [
            if !self.symmetric() {
                self.end(q, y, -1.)
            } else {
                -hi
            },
            hi,
        ]
    }
    fn contact_x(self, y: f64) -> f64 {
        if matches!(self.support, Support::Plane) {
            self.wall
        } else {
            (self.wall * self.wall - y * y).sqrt()
        }
    }
    fn end(self, q: f64, y: f64, sign: f64) -> f64 {
        let x = self.contact_x(y);
        let (mut a, mut b) = (0., HALF);
        for _ in 0..52 {
            let t = (a + b) / 2.;
            let [u, _, z] = self.point(sign * t, q, y);
            let clear = if let Support::Bands(b) = self.support {
                u > self.wall || u.hypot(y) > b[usize::from(sign > 0.)].radius(z)
            } else {
                u > x
            };
            if clear {
                a = t
            } else {
                b = t
            }
        }
        sign * ((a + b) / 2.)
    }
    // Flux of (x - wall_x(y), 0, 0) through the exposed tube. The
    // field has unit divergence and vanishes on both contact patches.
    pub(super) fn volume(self) -> f64 {
        let sum = |span: f64, f: &dyn Fn(f64) -> f64| {
            let h = span / 8.;
            (0..8)
                .map(|i| integrate(i as f64 * h, (i + 1) as f64 * h, f))
                .sum::<f64>()
        };
        if let Some(curve) = self.curve {
            return 2.
                * sum(PI, &|phi| {
                    let (s, c) = phi.sin_cos();
                    let y = self.r * s;
                    let wall = self.contact_x(y);
                    let [lo, hi] = self.ends(self.r * c, y);
                    self.r
                        * c
                        * sum((hi - lo) / PI, &|u| {
                            let v = curve.sample((lo + HALF) / PI + u);
                            let dz = v.dz * (1. + c * v.depth * v.curvature)
                                - c * (curve.end - curve.start) * v.dx / v.speed;
                            // Use the same exterior as the trim, including the
                            // change in radius across a sloped contact.
                            let base = if let Support::Bands(skins) = self.support {
                                let z = v.z - c * v.depth * v.dx / v.speed;
                                (skins[0].radius(z).powi(2) - y * y).sqrt()
                            } else {
                                wall
                            };
                            (v.x + c * v.depth * v.dz / v.speed - base) * dz
                        })
                });
        }
        let dz = |q: f64, t: f64| {
            let (s, c) = t.sin_cos();
            let speed = (self.rx * s).hypot(self.rz * c);
            self.rz * c * (1. + q * self.rx * self.rz / speed.powi(3))
        };
        if let Support::Bands(skins) = self.support {
            // Integrate x dz dy over the exposed tube. Subtract the
            // contact patches via their own primitives in z. A constant
            // per y cancels around each closed trim.
            return 2.
                * sum(PI, &|phi| {
                    let (s, c) = phi.sin_cos();
                    let (q, y) = (self.r * c, self.r * s);
                    let ends = self.ends(q, y);
                    let side = |i: usize| {
                        let h = ends[i];
                        let arc = sum(h, &|t| self.point(t, q, y)[0] * dz(q, t));
                        let z = self.point(h, q, y)[2];
                        arc - integrate(self.z + if i == 0 { -self.rz } else { self.rz }, z, |v| {
                            (skins[i].radius(v).powi(2) - y * y).sqrt()
                        })
                    };
                    q * (side(1) - side(0))
                });
        }
        4. * sum(PI, &|phi| {
            let (s, c) = phi.sin_cos();
            let q = self.r * c;
            let y = self.r * s;
            let x = self.contact_x(y);
            q * sum(self.end(q, y, 1.), &|t| {
                (self.point(t, q, y)[0] - x) * dz(q, t)
            })
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Curve {
    pub p: [Rz; 4],
    pub start: f64,
    pub end: f64,
}
struct Sample {
    x: f64,
    z: f64,
    dx: f64,
    dz: f64,
    speed: f64,
    depth: f64,
    acceleration: f64,
    curvature: f64,
}
impl Curve {
    // On each interval the acceleration is linear, so its norm is
    // bounded by its values at the endpoints. Bound speed from below
    // between samples too, then use curvature <= |a| / speed².
    fn regular(self, top: f64, bottom: f64, r: f64) -> bool {
        let radius = self.start.max(self.end);
        let h = self.p[3][1] - self.p[0][1];
        let slope = (top - bottom).abs() / (h + 2. * radius);
        // The wall at offset y is sqrt(R(z)^2-y^2). Bound the steepest
        // such generator across all transverse samples.
        let tilt = slope / (1. - (r / top.min(bottom)).powi(2)).sqrt();
        const N: usize = 64;
        let mut left = self.sample(0.);
        for i in 1..=N {
            let right = self.sample(i as f64 / N as f64);
            let acc = left.acceleration.max(right.acceleration);
            let speed = left.speed.min(right.speed) - acc / (2. * N as f64);
            if speed <= 0. || radius * acc >= 0.98 * speed * speed {
                return false;
            }
            // On a cone require a single crossing per arm. Away from the
            // wall the path may turn freely. Near it, even the inner
            // offset must outrun the steepest generator.
            if slope > 0. {
                let delta = acc / (2. * N as f64);
                let reach = left.speed.max(right.speed) + delta;
                if left.x.min(right.x) - radius - reach / (2. * N as f64) <= top.max(bottom) {
                    let sign = if i <= N / 2 { 1. } else { -1. };
                    let dx = (sign * left.dx).min(sign * right.dx) - delta;
                    let dz = left.dz.max(right.dz) + delta;
                    let rate = (dx - tilt * dz) * (1. - radius * acc / speed.powi(2));
                    if rate <= (self.end - self.start).abs() * (1. + tilt)
                        || (left.z - self.p[0][1] - h / 2.).abs() <= radius + reach / N as f64
                    {
                        return false;
                    }
                }
            }
            left = right;
        }
        true
    }
    fn sample(self, u: f64) -> Sample {
        let v = 1. - u;
        let [[x, dx, ax], [z, dz, az]] = [0, 1].map(|k| {
            let [a, b, c, d] = self.p.map(|p| p[k]);
            [
                v * v * v * a + 3. * v * u * (v * b + u * c) + u * u * u * d,
                3. * (v * v * (b - a) + 2. * v * u * (c - b) + u * u * (d - c)),
                6. * (v * (a - 2. * b + c) + u * (b - 2. * c + d)),
            ]
        });
        let speed = dx.hypot(dz);
        Sample {
            x,
            z,
            dx,
            dz,
            speed,
            depth: v * self.start + u * self.end,
            acceleration: ax.hypot(az),
            curvature: (dx * az - dz * ax) / speed.powi(3),
        }
    }
}
