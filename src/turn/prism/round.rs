//! Replace the four outer walls of an inset prism with tangent planes,
//! quarter cylinders and spherical octants. The caps retain their own cuts.
use super::*;
use crate::mesh::{dot, Mesh, Resolution};
use std::f64::consts::{FRAC_PI_2, PI};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Round {
    half: Point,
    pub radius: f64,
}

// Each patch has a right-handed local frame. The origin is the lower
// corner of a rectangle, the start of a cylinder axis or a sphere center.
pub(crate) enum Patch {
    Flat(Point, Point, Point),
    Strip(Point, Point, Point, Point),
    Corner(Point, Point, Point, Point),
}
use Patch::*;

fn scale(v: Point, s: f64) -> Point {
    v.map(|x| x * s)
}
fn add(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] + b[i])
}
fn axis(i: usize, s: f64) -> Point {
    let mut a = [0.; 3];
    a[i] = s;
    a
}

impl Round {
    pub(super) fn new(
        size: [Length; 3],
        radius: Length,
        tools: &BTreeMap<String, Prism>,
    ) -> Result<Self> {
        let r = radius.positive("edge radius")?.mm();
        if size.iter().any(|d| d.nm() - 2 * radius.nm() < 1000) {
            return Err("round needs at least 1 um of flat stock between opposite edges".into());
        }
        let half = size.map(|v| v.mm() / 2. - r);
        for (name, t) in tools {
            let clear = |p: [Length; 2], reach: f64| {
                (0..2).all(|i| p[i].mm().abs() + reach < half[i] - EPS)
            };
            let ok = match &t.outline {
                Footprint::Disk { center, diameter } => clear(*center, diameter.mm() / 2.),
                Footprint::Web { .. } => false,
                Footprint::Polygon(poly) => poly.iter().all(|p| clear(*p, 0.)),
            };
            if !ok {
                return Err(format!(
                    "{name} must stay inside the flat face, clear of the round"
                ));
            }
        }
        Ok(Self { half, radius: r })
    }
    pub(super) fn extra(self) -> f64 {
        let [x, y, z] = self.half.map(|d| 2. * d);
        let r = self.radius;
        // The inset prism already includes the two end slabs.
        2. * r * z * (x + y) + PI * r * r * (x + y + z + 4. * r / 3.)
    }
    pub(crate) fn replaces(self, face: &Face) -> bool {
        let e = face.rings[0][0];
        face.cap.is_none()
            && e.angle == 0.
            && (0..2)
                .any(|i| (e.a[i].abs() - self.half[i]).abs() < EPS && (e.b[i] - e.a[i]).abs() < EPS)
    }
    pub(crate) fn patches(self) -> Vec<Patch> {
        let mut out = Vec::with_capacity(24);
        let d = self.half;
        let r = self.radius;
        let o = [0., 0., d[2] + r];
        for i in 0..3 {
            let (j, k) = ((i + 1) % 3, (i + 2) % 3);
            for a in [-1., 1.] {
                if i != 2 {
                    let p = add(
                        add(add(o, axis(i, a * (d[i] + r))), axis(j, -a * d[j])),
                        axis(k, -d[k]),
                    );
                    out.push(Flat(p, axis(j, 2. * a * d[j]), axis(k, 2. * d[k])));
                }
                for b in [-1., 1.] {
                    let (u, v) = (axis(j, a), axis(k, b));
                    let p = add(
                        add(add(o, scale(u, d[j])), scale(v, d[k])),
                        axis(i, -a * b * d[i]),
                    );
                    out.push(Strip(p, u, v, axis(i, 2. * a * b * d[i])));
                    if i == 2 {
                        for c in [-1., 1.] {
                            let center = [a * d[0], b * d[1], o[2] + c * d[2]];
                            let (s, t) = if a * b * c > 0. { (u, v) } else { (v, u) };
                            out.push(Corner(center, s, t, axis(2, c)));
                        }
                    }
                }
            }
        }
        out
    }
    pub(crate) fn normal(self, mut p: Point) -> Point {
        p[2] -= self.half[2] + self.radius;
        let d = std::array::from_fn(|i| p[i] - p[i].clamp(-self.half[i], self.half[i]));
        scale(d, 1. / dot(d, d).sqrt())
    }

    pub(super) fn append(
        self,
        m: &mut Mesh,
        quality: Resolution,
        volume: f64,
        assembly: bool,
        mut vertex: impl FnMut(&mut Mesh, Point) -> u32,
    ) -> Result<()> {
        let r = self.radius;
        let mut stretch = 1.;
        let n = if let Some(sag) = quality.adaptive {
            // The octant controls the worst chord. Its unit-radius
            // plane error is below 0.71 / n² for 3..=128 divisions.
            // Bound lost volume on nearly spherical stock too. The
            // cylinder fraction is 1 - sinc(pi/2n), and the octant
            // fraction is below 1.43 / n² over this same range.
            let corner = PI * r.powi(3) * 4. / 3.;
            let strips = PI * r * r * 2. * self.half.iter().sum::<f64>();
            let count = |loss: f64| {
                ((r * 0.71 / sag).max(loss / (0.0048 * volume)).sqrt().ceil() as usize).max(3)
            };
            let n = count(0.412 * strips + 1.43 * corner);
            // Equal-area strip arcs remove the cylinder loss. Use the same
            // scale on both sides of each seam and keep all six flats fixed.
            let reduced = count(1.43 * corner);
            if assembly && reduced < n && reduced <= 128 {
                stretch = crate::turn::sector_scale(reduced);
                reduced
            } else {
                n
            }
        } else {
            quality.radial / 4
        };
        if n > 128 || m.faces.len() + 8 * n * n + 24 * n + 8 > crate::mesh::MAX_TRIANGLES {
            return Err("edge round exceeds mesh budget".into());
        }
        // Sine coordinates give equally spaced circular arcs on all
        // three boundaries of an octant, shared with the strips.
        let arc: Vec<_> = (0..=n)
            .map(|i| (FRAC_PI_2 * i as f64 / n as f64).sin())
            .collect();
        // Pull samples away from the crowded center of the octant.
        // Equal factors at t and 1-t preserve its three circular edges.
        let weight: Vec<_> = arc
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let t = i as f64 / n as f64;
                s * (1. - 0.8 * t * (1. - t))
            })
            .collect();
        let radius = |pole: bool| if pole { r } else { r * stretch };
        for patch in self.patches() {
            match patch {
                Flat(p, u, v) => {
                    let [a, b, c, d] =
                        [p, add(p, u), add(add(p, u), v), add(p, v)].map(|q| vertex(m, q));
                    m.faces.extend([[a, b, c], [a, c, d]]);
                }
                Strip(p, u, v, w) => {
                    let mut prev = [0; 2];
                    for i in 0..=n {
                        let r = radius(i == 0 || i == n);
                        let q = add(p, add(scale(u, r * arc[n - i]), scale(v, r * arc[i])));
                        let [b, c] = [q, add(q, w)].map(|q| vertex(m, q));
                        let [a, d] = prev;
                        if i > 0 {
                            m.faces.extend([[a, b, c], [a, c, d]]);
                        }
                        prev = [b, c];
                    }
                }
                Corner(p, u, v, w) => {
                    let mut prev = Vec::new();
                    for i in 0..=n {
                        let row: Vec<_> = (0..=n - i)
                            .map(|j| {
                                let k = n - i - j;
                                let boundary = i == 0 || j == 0 || k == 0;
                                let a = if boundary { &arc } else { &weight };
                                let d = add(add(scale(u, a[k]), scale(v, a[j])), scale(w, a[i]));
                                let length = if boundary { 1. } else { dot(d, d).sqrt() };
                                vertex(
                                    m,
                                    add(p, scale(d, radius(i == n || j == n || k == n) / length)),
                                )
                            })
                            .collect();
                        if i > 0 {
                            for j in 0..row.len() {
                                m.faces.push([prev[j], prev[j + 1], row[j]]);
                                if j > 0 {
                                    m.faces.push([prev[j], row[j], row[j - 1]]);
                                }
                            }
                        }
                        prev = row;
                    }
                }
            }
        }
        Ok(())
    }
}
