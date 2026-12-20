//! Partition a radial tool by wall events and integrate its material intervals.
use super::*;

impl Pass {
    pub(super) fn split(
        bands: &[Band],
        t: Tool,
        add: bool,
        end: Option<f64>,
        beta: f64,
        [first, last]: [f64; 2],
    ) -> Result<Vec<Self>> {
        let top = bands.iter().map(|b| b.a[1].max(b.b[1])).fold(0., f64::max);
        let lo = t.z - t.r;
        let hi = t.z + t.r;
        if hi < CLEAR
            || lo > top - CLEAR
            || lo.abs() < CLEAR
            || (hi - top).abs() < CLEAR
            || (lo <= 0. && hi >= top)
        {
            return Err("radial tool misses, grazes or spans both ends of the part".into());
        }
        if add && (lo <= 0. || hi >= top) {
            return Err("join needs solid support above and below the boss".into());
        }
        // A flat step limits the tool along its axis. Split the
        // angular sweep there and keep a shared knot on its generator.
        let first = first.max(0.);
        let last = last.min(top);
        if last - first < CLEAR {
            return Err("drill leaves no clear material interval".into());
        }
        let mut levels = vec![first, last];
        // A change of slope is an event on the tool. Opposite walls need
        // not change slope at the same height.
        // A joined cylinder starts on the outside. Its through bore
        // starts on the inside. Only the starting surface can graze a tip.
        let touches = |b: &Band| end.is_none() || (b.a[1] < b.b[1]) == add || b.a[1] == b.b[1];
        for b in bands {
            let z = b.a[1];
            if z > first && z < last {
                if (b.b[1] == z && end.is_some())
                    || touches(b) && (lo - z).abs().min((hi - z).abs()) < CLEAR
                {
                    return Err("radial tool grazes a shoulder or boss crosses it".into());
                }
                levels.push(z);
            }
        }
        levels.sort_by(f64::total_cmp);
        levels.dedup();
        let mut parts = vec![];
        for range in levels.windows(2) {
            let (l, h) = (range[0], range[1]);
            let (mut outer, mut inner) = (None, None);
            for &b in bands {
                let (a, z) = (b.a[1].min(b.b[1]), b.a[1].max(b.b[1]));
                if z <= l && (!touches(&b) || l == 0. || l > lo)
                    || a >= h && (!touches(&b) || h == top || h < hi)
                    || z < l - CLEAR
                    || a > h + CLEAR
                {
                    continue;
                }
                let near = |t: f64| (a - t).abs().min((z - t).abs()) < CLEAR;
                if touches(&b) && (l == lo && near(lo) || h == hi && near(hi)) {
                    return Err("radial tool grazes a band edge. Move the center height or change the diameter".into());
                }
                if a > l || z < h || b.center.is_some() {
                    return Err(
                        "drill needs straight wall bands or a flat outer step with clearance"
                            .into(),
                    );
                }
                let side = if b.a[1] < b.b[1] {
                    &mut outer
                } else {
                    &mut inner
                };
                if side.replace(b).is_some() {
                    return Err("radial tool meets multiple wall intervals".into());
                }
            }
            let outer = outer.ok_or("no exterior wall for radial tool")?;
            let amin = outer.radius(l).min(outer.radius(h));
            let amax = outer.radius(l).max(outer.radius(h));
            if amin * beta.sin() <= t.r + CLEAR || end.is_some_and(|e| e <= amax + CLEAR) {
                return Err(
                    "radial openings overlap at the exterior or the boss ends inside the wall"
                        .into(),
                );
            }
            parts.push(Self {
                outer,
                inner,
                add,
                end,
                span: Span {
                    tool: t,
                    a: if l > lo { t.phase(l) } else { -FRAC_PI_2 },
                    b: if h < hi { t.phase(h) } else { FRAC_PI_2 },
                },
            });
        }
        for pair in parts.windows(2) {
            let [a, b] = [pair[0].outer, pair[1].outer];
            let same = pair[0].inner == pair[1].inner;
            let continuous = same
                || matches!((pair[0].inner, pair[1].inner),
                (Some(lo),Some(hi)) if lo.a == hi.b);
            let step = same
                && end.is_none()
                && bands
                    .iter()
                    .any(|q| q.a == a.b && q.b == b.a && q.a[1] == q.b[1]);
            if !continuous || !(a == b || a.b == b.a || step) {
                return Err("drill requires continuous walls or a flat outer step".into());
            }
        }
        if end.is_some() {
            // A corner on the other wall changes support validation
            // but leaves this cylinder continuous.
            parts.dedup_by(|next, prior| {
                let same = if add {
                    next.outer == prior.outer
                } else {
                    next.inner == prior.inner
                };
                if same {
                    prior.span.b = next.span.b;
                }
                same
            });
        }
        Ok(parts)
    }
    // At y = inner(z) sin(beta) adjacent cuts meet. Split at both
    // roots of the line-circle intersection, including on conical bores.
    pub(super) fn intervals(&self, beta: f64) -> Result<Vec<Span>> {
        let s = self.span;
        let Some(b) = self.inner.filter(|_| !self.add && s.tool.slope == 0.) else {
            return Ok(vec![s]);
        };
        let t = s.tool;
        let m = (b.b[0] - b.a[0]) / (b.b[1] - b.a[1]) * beta.sin();
        let d = b.radius(t.z) * beta.sin();
        let norm = 1. + m * m;
        let mid = -m * d / norm;
        let delta = t.r * t.r - d * d / norm;
        let mut ts = vec![s.a, s.b];
        if delta >= -CLEAR * t.r {
            if delta.abs() <= CLEAR * t.r
                && mid >= t.r * s.a.sin() - CLEAR
                && mid <= t.r * s.b.sin() + CLEAR
            {
                return Err("radial tools nearly tangent at the inner wall".into());
            }
            if delta > 0. {
                for z in [mid - (delta / norm).sqrt(), mid + (delta / norm).sqrt()] {
                    let a = t.phase(t.z + z);
                    if (a - s.a).abs().min((a - s.b).abs()) * t.r < CLEAR {
                        return Err("radial intersection grazes an end face".into());
                    }
                    if a > s.a && a < s.b {
                        ts.insert(ts.len() - 1, a)
                    }
                }
            }
        }
        Ok(ts
            .windows(2)
            .map(|w| Span {
                tool: t,
                a: w[0],
                b: w[1],
            })
            .collect())
    }
    pub(super) fn volume(&self, s: Span, beta: f64) -> f64 {
        if s.tool.slope != 0. {
            return match self.end {
                Some(end) => s.displaced(self.outer, end) * if self.add { 1. } else { -1. },
                None => s.displaced(self.outer, 0.) - s.displaced(self.inner.unwrap(), 0.),
            };
        }
        let f = |a: f64| {
            let [y, z] = s.tool.section(a);
            let strip = |x: f64| x * y - 0.5 * y * y / beta.tan();
            let disk = |b: Band| {
                let r = b.radius(z);
                if y >= r * beta.sin() {
                    0.5 * beta * r * r
                } else {
                    0.5 * (strip(axial(r, y)) + r * r * (y / r).asin() - 0.5 * y * y / beta.tan())
                }
            };
            let from = if self.add {
                disk(self.outer)
            } else {
                self.inner.map_or(0., disk)
            };
            let to = self.end.map_or_else(|| disk(self.outer), strip);
            (to - from) * y * if self.add { 1. } else { -1. }
        };
        let step = (s.b - s.a) / 8.;
        (0..8)
            .map(|i| integrate(s.a + i as f64 * step, s.a + (i + 1) as f64 * step, f))
            .sum()
    }
}
