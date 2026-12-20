//! Four cubic quadrants symmetric about local Y.
use super::*;

// Reach is the tangent handle as a percentage of the half span.
#[derive(Debug, Copy, Clone, PartialEq)]
pub(crate) struct Crown {
    pub reach: [u8; 2],
    offset: f64,
    pub area: f64,
}
impl Crown {
    pub fn new(reach: [u8; 2]) -> Result<Self> {
        if !reach.iter().all(|v| (20..=100).contains(v)) {
            return Err("crown needs two percentages from 20 to 100 for +Y and -Y".into());
        }
        // Integrate x dy and xy dy on a unit cubic quadrant. Center
        // at the area centroid so existing loft offsets remain meaningful.
        let [[a, m], [b, n]] = reach.map(|v| {
            let s = f64::from(v) * 0.01;
            [
                0.5 + s * (0.6 - 0.15 * s),
                1. / 6. + s * (0.3 + s * (6. - 9. * s) / 280.),
            ]
        });
        Ok(Self {
            reach,
            offset: (m - n) / (a + b),
            area: (a + b) * 0.5,
        })
    }
    // Counter-clockwise, starting at the rightmost point. Mesh and
    // boundary representation consume the same four control polygons.
    pub fn quadrant(self, i: usize) -> [Pair; 4] {
        let s = f64::from(self.reach[i / 2]) * 0.01;
        let mut q = [[1., 0.], [1., s], [s, 1.], [0., 1.]];
        if i % 2 == 1 {
            q.reverse()
        }
        q.map(|[x, y]| {
            [
                if i == 1 || i == 2 { -x } else { x },
                (if i < 2 { y } else { -y }) - self.offset,
            ]
        })
    }
    pub fn ring(self, n: usize, r: f64, tol: Option<f64>) -> Result<Vec<Pair>> {
        let mut ring = Vec::new();
        for i in [0, 2] {
            let start = ring.len();
            let q = self.quadrant(i);
            let point = |t: f64| {
                let u = 1. - t;
                std::array::from_fn(|k| {
                    u * u * u * q[0][k]
                        + 3. * u * t * (u * q[1][k] + t * q[2][k])
                        + t * t * t * q[3][k]
                })
            };
            if let Some(e) = tol {
                let mut t = 0_f64;
                while t < 1. - 1e-12 {
                    if ring.len() + (ring.len() - start) >= 512 {
                        return Err("crowned loft exceeds 512 section samples".into());
                    }
                    ring.push(point(t));
                    let mut h = (1. - t).min(0.1);
                    // At most h²/8 times the largest acceleration normal
                    // to this chord. Its extremum is at one of the ends.
                    loop {
                        let [x, y] = point(t);
                        let [u, v] = point(t + h);
                        let d = (u - x).hypot(v - y);
                        let bends = |s: f64| {
                            let [a, b] = [0, 1].map(|k| {
                                (1. - s) * (q[0][k] - 2. * q[1][k] + q[2][k])
                                    + s * (q[1][k] - 2. * q[2][k] + q[3][k])
                            });
                            ((u - x) * b - (v - y) * a).abs()
                        };
                        let distance = 0.75 * r * h * h * bends(t).max(bends(t + h));
                        if distance <= e * d {
                            break;
                        }
                        h *= 0.99 * (e * d / distance).sqrt();
                    }
                    t += h;
                }
            } else {
                let count = n.div_ceil(4);
                ring.extend((0..count).map(|j| point(j as f64 / count as f64)));
            }
            // Share the samples on both sides, even at variable steps.
            ring.push(q[3]);
            for j in (start + 1..ring.len() - 1).rev() {
                let [x, y] = ring[j];
                ring.push([-x, y]);
            }
        }
        Ok(ring)
    }
    // Invert y - x in the first quadrant. Its derivative is positive
    // even at the two axis tangencies. Return an outward gradient.
    pub fn normal(self, [x, y]: Pair) -> Pair {
        let y = y + self.offset;
        let s = f64::from(self.reach[usize::from(y < 0.)]) * 0.01;
        let (mut l, mut h) = (0., 1.);
        for _ in 0..24 {
            let t = (l + h) * 0.5;
            let v = 1. - t;
            if (t - v) * (1. + v * t * (2. - 3. * s)) < y.abs() - x.abs() {
                l = t
            } else {
                h = t
            }
        }
        let dy = |t: f64| (1. - t) * (s * (1. - t) + 2. * t * (1. - s));
        [dy(l).copysign(x), dy(1. - l).copysign(y)]
    }
}
