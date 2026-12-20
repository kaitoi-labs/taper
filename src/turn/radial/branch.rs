//! Intersect a pitched radial cylinder with successive straight wall bands.
//! The lip, both cylinders and both openings share one angular partition.
use super::*;

impl Tool {
    // A single inclined bore can hit a different sequence of bands on
    // each side. Intersect their angular intervals to get one cylinder.
    pub(super) fn through(self, bands: &[Band], beta: f64) -> Result<Vec<Pass>> {
        let outer = self.inclined(bands, true, None, beta)?;
        let inner = self.inclined(bands, false, None, beta)?;
        let mut passes = vec![];
        for o in outer {
            for i in &inner {
                let a = o.span.a.max(i.span.a);
                let b = o.span.b.min(i.span.b);
                if a >= b {
                    continue;
                }
                if (b - a) * self.r < CLEAR {
                    return Err("bore seams are too close together".into());
                }
                passes.push(Pass {
                    outer: o.outer,
                    inner: i.inner,
                    span: Span { tool: self, a, b },
                    add: false,
                    end: None,
                });
            }
        }
        Ok(passes)
    }
    pub(super) fn inclined(
        self,
        bands: &[Band],
        add: bool,
        end: Option<f64>,
        beta: f64,
    ) -> Result<Vec<Pass>> {
        let m = self.slope;
        let stretch = m.hypot(1.);
        let r = self.r;
        let error = "inclined branch needs continuous straight wall bands and clear rims";
        let mut parts = vec![];
        for &b in bands {
            let [a, z] = [b.a[1], b.b[1]];
            let outer = b.a[0].max(b.b[0]);
            let reach = r * stretch + CLEAR;
            if a.max(z) < self.z + (outer * m).min(0.) - reach
                || a.min(z) > self.z + (outer * m).max(0.) + reach
            {
                continue;
            }
            let h = |[w, z]: Rz| z - self.z - m * w;
            // A base or a floor behind the opening need not block it.
            // Compare both rim heights in the sheared section.
            if b.center.is_none()
                && (h(b.a).min(h(b.b)) > reach
                    || h(b.a).max(h(b.b)) < -reach
                    || (a == z && b.a[0].min(b.b[0]) == 0. && h([outer, z]).abs() > reach))
            {
                continue;
            }
            if b.center.is_some() || a == z {
                return Err(error.into());
            }
            if (a < z) != add {
                continue;
            }
            let [low, high] = if add { [b.a, b.b] } else { [b.b, b.a] };
            let k = m * b.radial_slope();
            if k.abs() >= 0.7
                || [low, high]
                    .iter()
                    .any(|&p| (h(p).abs() - r * stretch).abs() < CLEAR)
                || low[0].min(high[0]) * beta.sin().min((1. - k * k).sqrt()) <= r + CLEAR
                || end.is_some_and(|e| e - r * m.abs() / stretch <= outer + CLEAR)
            {
                return Err(error.into());
            }
            // Solve u + sin(pitch)*sqrt(R²-r²+u²) = (z-z0)/stretch
            // for the signed height u in the normal section at a corner.
            let angle = |[w, z]: Rz| {
                let k = (z - self.z) / stretch;
                let d = 1. / (stretch * stretch);
                let u = (k - m / stretch * (k * k + d * (w * w - r * r)).sqrt()) / d;
                (u / r).clamp(-1., 1.).asin()
            };
            let span = Span {
                tool: self,
                a: angle(low),
                b: angle(high),
            };
            if span.a >= span.b {
                return Err(error.into());
            }
            parts.push(Pass {
                outer: b,
                inner: (!add).then_some(b),
                span,
                add,
                end,
            });
        }
        parts.sort_by(|a, b| a.span.a.total_cmp(&b.span.a));
        if parts.is_empty()
            || parts[0].span.a != -FRAC_PI_2
            || parts.last().unwrap().span.b != FRAC_PI_2
            || parts.windows(2).any(|w| {
                w[0].span.b != w[1].span.a
                    || if add {
                        w[0].outer.b != w[1].outer.a
                    } else {
                        w[0].outer.a != w[1].outer.b
                    }
            })
        {
            return Err(error.into());
        }
        Ok(parts)
    }
}

impl Span {
    pub(super) fn root(self, b: Band, v: f64) -> Point {
        let [y, z] = self.at(v);
        let m = self.tool.slope;
        let h = self.tool.z + (z - self.tool.z) * m.hypot(1.);
        let x = b.intersect(m, h, y);
        [x, y, h + m * x]
    }
    pub(super) fn on(self, b: Band, v: f64) -> Rz {
        if self.tool.slope == 0. {
            return self.at(v);
        }
        let [_, y, z] = self.root(b, v);
        [y, z]
    }
    pub(crate) fn lip(self, end: f64, r: f64, v: f64) -> Point {
        let m = self.tool.slope;
        let (s, c) = (self.a + (self.b - self.a) * v).sin_cos();
        let q = r * s / m.hypot(1.);
        [end - m * q, r * c, self.tool.z + m * end + q]
    }
    // Flux of (x,0,m*x) has unit divergence and vanishes along the
    // cylinder. Integrate the covered cone and subtract from the end disk.
    // The odd component on the disk cancels over the full half circle.
    pub(super) fn displaced(self, b: Band, end: f64) -> f64 {
        let Tool { z: z0, slope: m, r } = self.tool;
        let stretch = m.hypot(1.);
        let f = |v| {
            let [x, y, z] = self.root(b, v);
            let radius = b.radius(z);
            let k = m * b.radial_slope();
            let dz = y * (stretch + m * (z - z0 - m * x) / (stretch * x)) / (1. - k * radius / x);
            0.5 * end * stretch * r * r
                - dz * (0.5 * (radius * radius * y.atan2(x) + x * y) - k * radius * y)
        };
        (self.b - self.a)
            * (0..4)
                .map(|j| integrate(j as f64 / 4., (j + 1) as f64 / 4., f))
                .sum::<f64>()
    }
}

// Each participating disk contains the branch axis, so a ray from
// that axis crosses the exposed union boundary exactly once.
impl Tool {
    pub(super) fn rims(self, passes: &[Pass], beta: f64) -> Result<Vec<(Span, Span)>> {
        let mut seams = vec![];
        let mut bores = vec![];
        for p in passes.iter().filter(|p| p.end.is_some()) {
            for s in p.intervals(beta)? {
                let t = s.tool;
                let [a, b] = [s.a, s.b].map(|angle| {
                    if t.z == self.z {
                        angle
                    } else {
                        let [y, z] = t.section(angle);
                        (z - self.z).atan2(y)
                    }
                });
                seams.extend([a, b]);
                if !p.add {
                    bores.push((a, b, t));
                }
            }
        }
        seams.sort_by(f64::total_cmp);
        seams.dedup_by(|x, y| (*x - *y).abs() < 1e-11);
        seams
            .windows(2)
            .map(|e| {
                let [a, b] = [e[0], e[1]];
                let mid = (a + b) / 2.;
                let tool = bores
                    .iter()
                    .find(|(lo, hi, _)| *lo <= mid && mid <= *hi)
                    .map_or(Tool { r: 0., ..self }, |v| v.2);
                let [u, v] = [a, b].map(|t| {
                    if tool.z == self.z {
                        t
                    } else {
                        t + ((self.z - tool.z) * t.cos() / tool.r).asin()
                    }
                });
                if (b - a) * self.r < CLEAR || (v - u) * self.r < CLEAR {
                    return Err("branch seams are too close together".into());
                }
                Ok((Span { tool: self, a, b }, Span { tool, a: u, b: v }))
            })
            .collect()
    }
}

#[derive(Clone, Copy, Default)]
pub(super) enum Shoulder {
    #[default]
    Plain,
    Across(f64),
    Trim(Tool, f64),
}
#[derive(Default)]
pub(super) struct Junction {
    pub tube: Option<(Tool, f64)>,
    pub setback: f64,
    pub shoulder: Shoulder,
}
impl Pattern {
    // Partition by the actual footprint. A positive setback changes
    // the wall events but leaves the tube and its end plane unchanged.
    pub(super) fn junction(
        &self,
        bands: &[Band],
        beta: f64,
        passes: &mut Vec<Pass>,
    ) -> Result<Junction> {
        let Some(Boss {
            diameter,
            z,
            end,
            blend,
            tilt,
        }) = self.join
        else {
            return Ok(Junction::default());
        };
        if tilt.unsigned_abs() >= 90 {
            return Err("join tilt must be between -90 and 90 degrees".into());
        }
        let e = end.positive("boss end")?.mm();
        let tool = Tool {
            r: diameter.positive("boss diameter")?.mm() / 2.,
            z: z.mm(),
            slope: -f64::from(tilt).to_radians().tan(),
        };
        if tilt != 0
            && (self.slot.is_some()
                || self.cuts.len() > 1
                || self.cuts.iter().any(|c| {
                    c.z != z || c.offset.nm() != 0 || c.tilt != tilt || c.diameter >= diameter
                }))
        {
            return Err("tilted join needs a matching centered bore or no cut, and no slot".into());
        }
        let d = if blend.nm() == 0 {
            0.
        } else {
            blend.positive("blend")?.mm()
        };
        if d > 0. && self.slot.is_some() {
            return Err("blended join does not support slots".into());
        }
        let t = Tool {
            r: tool.r + d,
            ..tool
        };
        let mut parts = if tilt == 0 {
            Pass::split(bands, t, true, Some(e), beta, [t.z - t.r, t.z + t.r])?
        } else {
            t.inclined(bands, true, Some(e), beta)?
        };
        let mut shoulder = Shoulder::Plain;
        if d > 0. {
            if let Some(toe) = tool.clearance(&parts, e, d)? {
                shoulder = Shoulder::Across(toe);
            } else if let [c] = self.cuts.as_slice() {
                // A wider coaxial bore removes the barrel. Invert
                // rho = r + d(1-u)^2 to trim the same quadratic.
                let excess = c.diameter.mm() / 2. - tool.r;
                if tilt == 0
                    && c.tilt == 0
                    && c.offset.nm() == 0
                    && c.z == z
                    && excess > CLEAR
                    && excess < d - CLEAR
                {
                    return Ok(Junction {
                        tube: None,
                        setback: d,
                        shoulder: Shoulder::Trim(tool, 1. - (excess / d).sqrt()),
                    });
                }
            }
            for p in &mut parts {
                p.span.tool = tool;
            }
        }
        passes.extend(parts);
        Ok(Junction {
            tube: Some((tool, e)),
            setback: d,
            shoulder,
        })
    }
}
impl Tool {
    fn clearance(self, parts: &[Pass], end: f64, d: f64) -> Result<Option<f64>> {
        let multi = parts.len() > 1;
        if multi && self.slope != 0. {
            return Err("a blend across wall bands needs a horizontal branch".into());
        }
        let mut high = 0_f64;
        for p in parts {
            let b = p.outer;
            let [a, z] = if multi {
                [0., 1.].map(|v| b.radius(p.span.at(v)[1]))
            } else {
                [b.a[0], b.b[0]]
            };
            high = high.max(a.max(z));
            if self.r + d > 0.6 * a.min(z) || b.radial_slope().abs() > 0.5 || self.slope.abs() > 0.8
            {
                return Err("blend needs non-grazing support. Limit the footprint radius to 60% of the wall radius, wall slope to 0.5 and tilt tangent to 0.8".into());
            }
        }
        if end - high <= d + self.r * self.slope.abs() / self.slope.hypot(1.) + CLEAR {
            return Err(
                "blend needs a free lip. Increase the boss end or reduce the setback".into(),
            );
        }
        Ok(multi.then_some(high + d))
    }
}
