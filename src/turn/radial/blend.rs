//! A tangent flare in planes through the branch axis. Its width is a
//! setback on both surfaces, not a constant rolling-ball radius.
use super::*;

impl Span {
    pub(super) fn expanded(self, d: f64) -> Self {
        Self {
            tool: Tool {
                r: self.tool.r + d,
                ..self.tool
            },
            ..self
        }
    }
    pub(super) fn toe(self, b: Band, d: f64, v: f64) -> Point {
        let m = self.tool.slope;
        let t = d / m.hypot(1.);
        let [x, y, z] = self.root(b, v);
        [x + t, y, z + t * m]
    }
    // At the host, intersect the tangent plane with a line parallel to
    // the axis on the boss. This gives the middle pole of a quadratic
    // whose other tangent is a generator of the boss, also on a cone.
    pub(crate) fn poles(self, b: Band, d: f64, v: f64) -> [Point; 3] {
        let p = self.expanded(d).root(b, v);
        let q = self.toe(b, d, v);
        let m = self.tool.slope;
        let nz = -b.radius(p[2]) * b.radial_slope();
        let t =
            (p[0] * (p[0] - q[0]) + p[1] * (p[1] - q[1]) + nz * (p[2] - q[2])) / (p[0] + m * nz);
        [p, [q[0] + t, q[1], q[2] + m * t], q]
    }
    pub(crate) fn trimmed(self, b: Band, d: f64, stop: f64, v: f64) -> [Point; 3] {
        let [p, h, q] = self.poles(b, d, v);
        if stop == 1. {
            return [p, h, q];
        }
        [
            p,
            std::array::from_fn(|i| p[i] + stop * (h[i] - p[i])),
            self.blend(b, d, stop, v),
        ]
    }
    pub(super) fn blend(self, b: Band, d: f64, u: f64, v: f64) -> Point {
        let [p, h, q] = self.poles(b, d, v);
        let a = 1. - u;
        std::array::from_fn(|i| a * a * p[i] + 2. * a * u * h[i] + u * u * q[i])
    }
    // Integrate only the extra material outside the sharp crossing.
    // In the branch normal plane rho = r + d (1-u)^2. The axial gap
    // at that same rho is the x gap times the slope correction.
    pub(super) fn strip(self, b: Band, d: f64, stop: f64, v: f64) -> f64 {
        integrate(0., stop, |u| {
            let s = self.expanded(d * (1. - u).powi(2));
            let dx = self.blend(b, d, u, v)[0] - s.root(b, v)[0];
            dx * s.tool.r * 2. * d * (1. - u)
        })
    }
    pub(super) fn extra(self, b: Band, d: f64, stop: f64) -> f64 {
        let strip = |v| self.strip(b, d, stop, v);
        self.tool.slope.hypot(1.)
            * (self.b - self.a)
            * (0..4)
                .map(|i| integrate(i as f64 / 4., (i + 1) as f64 / 4., strip))
                .sum::<f64>()
    }
}
// The mesh can share a border with a much longer triangle on the
// straight wall. Use the nominal tangent there and inside the shoulder,
// without changing the crease groups or adding any vertices.
impl Body {
    pub(crate) fn shade_blends(&self, positions: &[Point], normals: &mut [Point], limit: f64) {
        use crate::mesh::{cross, dot, sub};
        let Some(net) = &self.radial else { return };
        if limit == 1. {
            return;
        }
        if let Some(&Bridge(sheet)) = net.patches.iter().find(|p| matches!(p, Bridge(_))) {
            let Tool { r, z, .. } = sheet.span.tool;
            // At both tangent rims the support gives the normal exactly,
            // even for long triangles next to the trimmed wall.
            for s in net.sectors(false).step_by(2) {
                for (&[x, y, w], n) in positions.iter().zip(normals.iter_mut()) {
                    let a = s.c * x + s.s * y;
                    if a <= 0. {
                        continue;
                    }
                    let b = s.c * y - s.s * x;
                    let rho = b.hypot(w - z);
                    if (rho - r).abs() < 1e-8 && (a - sheet.toe).abs() < 1e-8 {
                        *n = [-s.s * b / r, s.c * b / r, (w - z) / r];
                    } else if (rho - r - sheet.width).abs() < 1e-8 {
                        let radial = x.hypot(y);
                        for wall in self
                            .bands
                            .iter()
                            .filter(|q| q.a[1] < q.b[1] && q.a[1] + 1e-8 < w && w < q.b[1] - 1e-8)
                        {
                            if (wall.radius(w) - radial).abs() < 1e-8 {
                                let k = wall.radial_slope();
                                *n = [x / radial, y / radial, -k].map(|v| v / k.hypot(1.));
                            }
                        }
                    }
                }
            }
            return;
        }
        let Some((mut arc, wall, d)) = net.patches.iter().find_map(|p| match *p {
            Blend(a, b, d, _) => Some((a, b, d)),
            Clipped(n) => Some((n.span, n.wall, n.width)),
            _ => None,
        }) else {
            return;
        };
        // All splits of the rim use the same quadratic on a single band.
        arc.a = -FRAC_PI_2;
        arc.b = FRAC_PI_2;
        let Tool { r, z, slope: m } = arc.tool;
        for s in net.sectors(false).step_by(2) {
            for (&[x, y, w], n) in positions.iter().zip(normals.iter_mut()) {
                let a = s.c * x + s.s * y;
                let b = s.c * y - s.s * x;
                if a <= 0. || b.abs() > r + d + 1e-8 {
                    continue;
                }
                let h = (w - z - m * a) / m.hypot(1.);
                let offset = b.hypot(h) - r;
                if offset < -1e-8 || offset > d + 1e-8 {
                    continue;
                }
                // Invert the quadratic radial coordinate. Require membership
                // on the actual shoulder, excluding its bore and free lip.
                let u = 1.
                    - if offset <= 1e-10 {
                        0.
                    } else {
                        (offset / d).min(1.).sqrt()
                    };
                let v = h.atan2(b.abs()) / PI + 0.5;
                let point = |v| arc.blend(wall, d, u, v);
                let delta = sub(point(v), [a, b.abs(), w]);
                if dot(delta, delta) > 1e-14 {
                    continue;
                }
                let [p, j, q] = arc.poles(wall, d, v);
                let du = std::array::from_fn(|i| (1. - u) * (j[i] - p[i]) + u * (q[i] - j[i]));
                let dv = sub(point((v + 1e-6).min(1.)), point((v - 1e-6).max(0.)));
                let dir = cross(dv, du);
                let len = dot(dir, dir).sqrt();
                let target = Sector {
                    reflected: b < 0.,
                    ..s
                }
                .map(dir.map(|x| x / len));
                if dot(target, *n) > limit {
                    *n = target
                }
            }
        }
    }
}
