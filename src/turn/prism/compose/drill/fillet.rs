//! Roll a ball along two offset cylinders. The circle at each station
//! is normal to the center path and touches both original surfaces.
use super::*;
use crate::turn::integrate;

pub(crate) struct Roll {
    center: Point,
    start: Point,
    finish: Point,
    radius: f64,
    pub span: f64,
}

impl Roll {
    pub fn point(&self, t: f64) -> Point {
        let a = ((1. - t) * self.span).sin();
        let b = (t * self.span).sin();
        let n = std::array::from_fn(|i| a * self.start[i] + b * self.finish[i]);
        advance(self.center, n, self.radius / self.span.sin())
    }
}

impl Bore {
    pub fn roll(&self, wall: &Bore, rim: Rim, theta: f64) -> Roll {
        let (s, c) = theta.sin_cos();
        let a = wall.r - rim.size;
        let b = self.r + rim.size;
        let [d, _, z] = local(self.frame, wall.frame.origin);
        let x = b * c - d;
        let h = ((a - x) * (a + x)).sqrt() * if rim.side == 0 { -1. } else { 1. };
        Roll {
            center: self.frame.point([b * c, b * s, z + h]),
            start: self.frame.vector([-c, -s, 0.]),
            finish: self.frame.vector([x / a, 0., h / a]),
            span: (-c * x / a).acos(),
            radius: rim.size,
        }
    }
}

impl Composite {
    // A crease split can leave two copies of a contact vertex. Both
    // must get the same normal, independent of the face tessellation.
    pub(crate) fn shade_fillet(&self, points: &[Point], normals: &mut [Point]) {
        let Some((drill, rim)) = self
            .bores
            .iter()
            .find_map(|b| Some((b, b.finish.filter(|r| r.round)?)))
        else {
            return;
        };
        let wall = &self.bores[0];
        let [d, _, origin] = local(drill.frame, wall.frame.origin);
        let a = wall.r - rim.size;
        let b = drill.r + rim.size;
        let sign = if rim.side == 0 { -1. } else { 1. };
        for (&p, normal) in points.iter().zip(normals) {
            let [x, y, z] = local(drill.frame, p);
            let z = (z - origin) * sign;
            if z <= 0. || (x.hypot(y) - b).abs() > rim.size + EPS {
                continue;
            }
            // Project onto the center path by solving (p-C) · C' = 0.
            // Only accept points on the rolling sphere itself.
            let mut theta = y.atan2(x);
            for _ in 0..8 {
                let (s, c) = theta.sin_cos();
                let u = b * c - d;
                let h = ((a - u) * (a + u)).sqrt();
                let q = x + u * (1. - z / h);
                let residual = c * y - s * q;
                if residual.abs() < EPS * 0.01 {
                    let v = [x - b * c, y - b * s, sign * (z - h)];
                    let length = magnitude(v);
                    if (length - rim.size).abs() < EPS {
                        *normal = drill.frame.vector(v.map(|v| v / length));
                    }
                    break;
                }
                theta -= residual / (-s * y - c * q + b * s * s * (1. - z * a * a / h.powi(3)));
            }
        }
    }
}

// Integrate the height removed over the projection of the rolling band.
// The center moves at speed L along the common tangent. Differentiating
// the two contact normals along that tangent gives -B/L and A*(B sinθ/h)²/L.
// The axial component of the interpolated normal projects area to the disk.
pub(super) fn removed(stock: f64, bore: f64, offset: f64, r: f64) -> f64 {
    let a = stock - r;
    let b = bore + r;
    let slice = |theta: f64| {
        let (s, c) = theta.sin_cos();
        let x = offset + b * c;
        let h = ((a - x) * (a + x)).sqrt();
        let speed = b.hypot(b * s * x / h);
        let wall = a * (b * s / h).powi(2);
        let span = (-c * x / a).acos();
        let inv = 1. / span.sin();
        integrate(0., span, |phi| {
            let u = (span - phi).sin() * inv;
            let v = phi.sin() * inv;
            let nz = v * h / a;
            let y = x + r * (v * x / a - u * c);
            let depth = ((stock - y) * (stock + y)).sqrt() - (h + r * nz);
            depth * nz * r * (speed + r * (v * wall - u * b) / speed)
        })
    };
    let step = PI / 16.;
    2. * (0..16)
        .map(|j| integrate(j as f64 * step, (j + 1) as f64 * step, slice))
        .sum::<f64>()
}
