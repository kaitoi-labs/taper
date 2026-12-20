//! Across a ridge the two wall normals differ. End the ridge exactly
//! at the footprint. The first two cubic rails stop there, with their
//! section tangent along the shared latitude. Both remaining rails
//! travel at the same angular speed on the barrel on either side.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Bridge {
    pub span: Span,
    pub band: Span,
    pub wall: Band,
    pub width: f64,
    pub toe: f64,
}

impl Bridge {
    // An extra knot introduced by a drill partitions the same surface.
    // The full wall interval owns its shape, independently of the lip.
    fn phase(self, v: f64) -> f64 {
        let a = self.span.a + (self.span.b - self.span.a) * v;
        let s = (a - self.band.a) / (self.band.b - self.band.a);
        // Slow only at an actual wall crease, never at the symmetry plane.
        let lo = if self.band.a == -FRAC_PI_2 {
            0.
        } else {
            (1. - s).powi(4)
        };
        let hi = if self.band.b == FRAC_PI_2 {
            0.
        } else {
            s.powi(4)
        };
        s + s * (1. - s) * (hi - lo)
    }
    pub(super) fn at(self, v: f64) -> Rz {
        self.band.expanded(self.width).at(self.phase(v))
    }
    pub(crate) fn poles(self, v: f64) -> [Point; 4] {
        let Self {
            span,
            band,
            wall,
            width: d,
            toe,
        } = self;
        let t = self.phase(v);
        let [x, y, z] = band.expanded(d).root(wall, t);
        let u = 2. * d / (3. * (span.tool.r + d));
        let k = if band.a == -FRAC_PI_2 {
            1. - t
        } else if band.b == FRAC_PI_2 {
            t
        } else {
            0.
        };
        // At the mirror plane only y may vary to first order. Ease the
        // axial weight too, or the reflected patch leaves a ridge there.
        let k = k * k * (3. - 2. * k);
        let dy = -u * y;
        let dz = -u * (z - span.tool.z) * k;
        let dx = (wall.radius(z) * wall.radial_slope() * dz - y * dy) / x;
        let [a, b] = span.at(v);
        [
            [x, y, z],
            [x + dx, y + dy, z + dz],
            [toe - 2. * d / 3., a, b],
            [toe, a, b],
        ]
    }
    pub(super) fn point(self, u: f64, v: f64) -> Point {
        let [a, b, c, d] = self.poles(v);
        let t = 1. - u;
        std::array::from_fn(|i| {
            t * t * t * a[i] + 3. * u * t * t * b[i] + 3. * u * u * t * c[i] + u * u * u * d[i]
        })
    }
    // Subtract the part of the expanded barrel between this surface
    // and the end plane. Flux through a constant-x projection avoids
    // integrating through the crease of the original host twice.
    pub(super) fn removed(self, end: f64) -> f64 {
        self.removed_until(end, |v| (v, 1., 1.))
    }
    pub(super) fn removed_until(self, end: f64, limit: impl Fn(f64) -> (f64, f64, f64)) -> f64 {
        use crate::mesh::sub;
        let strip = |w| {
            let (v, stop, rate) = limit(w);
            let [a, b, c, d] = self.poles(v);
            let [p, q, r] = [sub(b, a), sub(c, b), sub(d, c)];
            let h = 1e-5;
            rate * integrate(0., stop, |u| {
                let t = 1. - u;
                let du = |i: usize| 3. * (t * t * p[i] + 2. * t * u * q[i] + u * u * r[i]);
                let dv = sub(self.point(u, v + h), self.point(u, v - h));
                (end - self.point(u, v)[0]) * (du(2) * dv[1] - du(1) * dv[2]) / (2. * h)
            })
        };
        (0..4)
            .map(|i| integrate(i as f64 / 4., (i + 1) as f64 / 4., strip))
            .sum()
    }
}
