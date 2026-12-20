//! A parallel drill can open the lip and terminate part way up the flare.
//! Use one trim as the shared parameter on both walls and the cut.
use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Breakout {
    pub span: Span,
    pub bore: Span,
    pub wall: Band,
    pub core: Band,
    pub width: f64,
    across: Option<([f64; 2], f64, f64)>,
}

impl Breakout {
    // Near a circle crossing the inverse quadratic has a square root.
    // Ease the drill angle there, and factor the difference of sines
    // so the first sample falls exactly on the surviving generator.
    fn section(self, v: f64) -> (Span, f64, f64) {
        let Span { tool: drill, a, b } = self.bore;
        let tube = self.span.tool;
        let dz = drill.z - tube.z;
        let full = drill.r > tube.r + dz.abs();
        let (start, t, rate) = if full {
            (a, a + (b - a) * v, 1.)
        } else if dz > 0. {
            (a, a + (b - a) * v * v, 2. * v)
        } else {
            (b, b - (b - a) * (1. - v).powi(2), 2. * (1. - v))
        };
        let (s, c) = t.sin_cos();
        let z = dz + drill.r * s;
        let y = drill.r * c;
        let rho = y.hypot(z);
        let excess = if full {
            rho - tube.r
        } else {
            4. * dz * drill.r * ((t - start) * 0.5).sin() * ((t + start) * 0.5).cos()
                / (rho + tube.r)
        };
        let angle = z.atan2(y);
        let speed = (b - a) * rate * drill.r * (drill.r + dz * s) / (rho * rho);
        (
            Span {
                tool: tube,
                a: angle,
                b: angle,
            },
            1. - (excess / self.width).max(0.).sqrt(),
            speed,
        )
    }
    pub(crate) fn bridge(self) -> Option<bridge::Bridge> {
        self.across.map(|([a, b], toe, _)| bridge::Bridge {
            span: self.span,
            band: Span { a, b, ..self.span },
            wall: self.wall,
            width: self.width,
            toe,
        })
    }
    // A wall crease moves the outer rail independently of the barrel.
    // Intersect each cubic section with the actual drill, preserving
    // its parameter on the full sheet for CAD trims and flux.
    fn limit(self, sheet: bridge::Bridge, v: f64) -> (f64, f64, f64) {
        let drill = self.bore.tool;
        let dz = drill.z - self.span.tool.z;
        // Use the square root of angle from the crossing on *every*
        // band. A seam can be arbitrarily close to the lip. Switching
        // back to linear angle there would make the next trim too steep.
        let (_, _, crossing) = self.across.unwrap();
        let a = (self.span.a - crossing).abs().sqrt();
        let b = (self.span.b - crossing).abs().sqrt();
        let w = a * (1. - v) + b * v;
        let t = v * (w + a) / (a + b);
        let [p, h, _, q] = sheet.poles(t);
        // Square distance relative to the barrel pole. Factor the
        // difference of sines to keep the tangent at the lip.
        let z0 = q[2] - drill.z;
        let delta = dz.signum() * w * w * 0.5;
        let offset = -4. * dz * self.span.tool.r * delta.sin() * (crossing + delta).cos();
        let mut lo = 0.;
        let mut hi = 1.;
        for _ in 0..48 {
            let u = 0.5 * (lo + hi);
            let diff = |j: usize| {
                (1. - u) * (1. - u) * ((1. - u) * (p[j] - q[j]) + 3. * u * (h[j] - q[j]))
            };
            let (dy, dz) = (diff(1), diff(2));
            if offset + dy * (2. * q[1] + dy) + dz * (2. * z0 + dz) > 0. {
                lo = u
            } else {
                hi = u
            }
        }
        (t, if w == 0. { 1. } else { hi }, 2. * w / (a + b))
    }
    pub(super) fn point(self, u: f64, v: f64) -> Point {
        if let Some(s) = self.bridge() {
            let (t, stop, _) = self.limit(s, v);
            s.point(u * stop, t)
        } else {
            let (a, stop, _) = self.section(v);
            a.blend(self.wall, self.width, u * stop, 0.)
        }
    }
    pub(super) fn inside(self, v: f64) -> Point {
        self.project(self.point(1., v))
    }
    pub(crate) fn rails(self, v: f64) -> [Point; 3] {
        let trim = self.point(1., v);
        [self.point(0., v), trim, self.project(trim)]
    }
    fn project(self, [_, y, z]: Point) -> Point {
        [axial(self.core.radius(z), y), y, z]
    }
    pub(super) fn resolve(
        bands: &[Band],
        hosts: &[Pass],
        drill: Tool,
        shoulder: (f64, branch::Shoulder),
        beta: f64,
        patches: &mut Vec<Patch>,
        openings: &mut Vec<Opening>,
    ) -> Result<f64> {
        let tube = hosts[0].span.tool;
        let end = hosts[0].end.unwrap();
        let (width, profile) = shoulder;
        let toe = if let branch::Shoulder::Across(x) = profile {
            Some(x)
        } else {
            None
        };
        let dz = drill.z - tube.z;
        let r = drill.r;
        let parts = Pass::split(
            bands,
            drill,
            false,
            Some(end),
            beta,
            [drill.z - r, drill.z + r],
        )?;
        let error = "lip breakout needs a continuous bore and a cut inside the blend footprint";
        let [cut] = parts.as_slice() else {
            return Err(error.into());
        };
        let core = cut.inner.ok_or(error)?;
        if core.radius(drill.z - r).min(core.radius(drill.z + r)) * beta.sin() <= r + CLEAR
            || dz.abs() + r >= tube.r + width - CLEAR
            || dz.abs() + r <= tube.r + CLEAR
            || (r - dz.abs() - tube.r).abs() <= CLEAR
            || dz.abs() + CLEAR >= tube.r.hypot(r)
        {
            return Err(error.into());
        }
        let full = r > tube.r + dz.abs();
        if toe.is_some() && (dz.abs() + CLEAR >= r || full) {
            return Err(
                "a cut across multiple bands must open the lip and cover the branch axis".into(),
            );
        }
        // Split where the two circles cross in the end plane. The
        // coincident generator borders both the channel and the lip.
        let z = (tube.r * tube.r - r * r + dz * dz) / (2. * dz);
        let crossing = if full {
            -dz.signum() * FRAC_PI_2
        } else {
            (z / tube.r).asin()
        };
        let cut_angle = ((z - dz) / r).clamp(-1., 1.).asin();
        let angle = |t: f64| {
            if full || t.abs() == FRAC_PI_2 {
                t
            } else if t == crossing {
                cut_angle
            } else {
                t - (dz * t.cos() / r).asin()
            }
        };
        let mut volume = if toe.is_some() {
            cut.volume(cut.span, beta)
        } else {
            0.
        };
        for host in hosts {
            let band = host.span;
            let wall = host.outer;
            if toe.is_some() {
                volume += host.volume(band.expanded(width), beta);
            }
            let mid = crossing.clamp(band.a, band.b);
            for (a, b) in [(band.a, mid), (mid, band.b)] {
                if a == b {
                    continue;
                }
                let span = Span { tool: tube, a, b };
                let bore = Span {
                    tool: drill,
                    a: angle(a),
                    b: angle(b),
                };
                if (b - a) * tube.r < CLEAR || (bore.b - bore.a) * r < CLEAR {
                    return Err("drill crossing grazes a wall seam. Move the cut height".into());
                }
                let n = Self {
                    span,
                    bore,
                    wall,
                    core,
                    width,
                    across: toe.map(|x| ([band.a, band.b], x, crossing)),
                };
                if dz * ((a + b) / 2. - crossing) > 0. {
                    if let Some(s) = n.bridge() {
                        volume -= s.removed_until(end, |v| n.limit(s, v));
                    } else {
                        let strip = |v| {
                            let (arc, stop, rate) = n.section(v);
                            rate * arc.strip(wall, width, stop, 0.)
                        };
                        volume += Pass { end: None, ..*cut }.volume(bore, beta)
                            + (0..8)
                                .map(|j| integrate(j as f64 / 8., (j + 1) as f64 / 8., strip))
                                .sum::<f64>();
                    }
                    for (base, inside, u) in [(wall, false, 0.), (core, true, 1.)] {
                        openings.push((
                            base,
                            n.point(u, 0.)[2],
                            n.point(u, 1.)[2],
                            Some(Flank(n, inside)),
                        ));
                    }
                    patches.extend([Clipped(n), Channel(n)]);
                    continue;
                }
                let x0 = if let Some(s) = n.bridge() {
                    volume -= s.removed(end);
                    patches.push(Bridge(s));
                    openings.push((wall, s.at(0.)[1], s.at(1.)[1], Some(Wrap(s))));
                    Start::Plane(s.toe)
                } else {
                    volume += host.volume(span, beta)
                        + span.extra(wall, width, 1.)
                        + cut.volume(bore, beta);
                    patches.push(Blend(span, wall, width, 1.));
                    let t = span.expanded(width);
                    openings.push((wall, t.at(0.)[1], t.at(1.)[1], Some(Skin(wall, Some(t)))));
                    Start::Wall(width)
                };
                let mut split = [None; 2];
                for (i, t) in [a, b].into_iter().enumerate() {
                    if t == crossing {
                        let x = toe.unwrap_or_else(|| span.toe(wall, width, i as f64)[0]);
                        let low = bore.root(core, i as f64)[0];
                        split[i] = Some((x - low) / (end - low));
                    }
                }
                patches.push(Lid { end, span, bore });
                for (arc, add, breaks, start) in [
                    (span, true, [None; 2], x0),
                    (bore, false, split, Start::Wall(0.)),
                ] {
                    patches.push(Barrel {
                        start,
                        span: arc,
                        inner: Some(core),
                        outer: wall,
                        end: Some(end),
                        add,
                        breaks,
                    });
                }
                openings.push((
                    core,
                    bore.at(0.)[1],
                    bore.at(1.)[1],
                    Some(Skin(core, Some(bore))),
                ));
            }
        }
        Ok(volume)
    }
}
