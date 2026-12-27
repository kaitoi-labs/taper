//! An opening that runs across the rim of round stock. In a plane x = constant
//! the two cylinders are strips. Only a corner reaching a cap can change the
//! order of their edges. Split there once for integration, display and CAD.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Face {
    Side(bool),
    Drill(bool),
    Cap(bool),
}
use self::Face::*;

fn sign(positive: bool) -> f64 {
    if positive {
        1.
    } else {
        -1.
    }
}
fn span(r: f64, x: f64) -> f64 {
    if r - x.abs() < 1e-11 {
        return 0.;
    }
    ((r - x.abs()) * (r + x.abs())).max(0.).sqrt()
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Clip {
    pub frame: Frame,
    pub radius: f64,
    pub r: f64,
    pub d: f64,
    pub h: f64,
    pub slope: f64,
    pub stretch: f64,
    pub ends: [f64; 2],
    pub common: bool,
    pub knots: Vec<f64>,
}

impl Clip {
    // X is the common perpendicular. The tool rises along Y.
    pub(super) fn resolve(model: &mut Composite, a: &Leaf, b: &Leaf, common: bool) -> Result<bool> {
        let z = a.frame.axes[2];
        let axis = b.frame.axes[2];
        let cross = cross3(axis, z);
        let sin = magnitude(cross);
        let x = normalized(cross);
        let frame = Frame {
            origin: a.frame.origin,
            axes: [x, cross3(z, x), z],
            ..IDENTITY
        };
        let [d, y, level] = local(frame, b.frame.origin);
        let cos = dot3(axis, z);
        let slope = if cos.abs() < 1e-12 { 0. } else { cos / sin };
        let stretch = 1. / sin;
        let h = level - y * slope;
        let (radius, r) = (a.radius, b.radius);
        let reach = radius * slope.abs() + r * stretch;
        let [lo, hi] = a.z;
        let clear = h - reach > lo + EPS && h + reach < hi - EPS;
        if clear && (!common || slope == 0.) {
            return Ok(false);
        }
        if d.abs() + r >= radius - EPS || h <= lo + EPS || h >= hi - EPS || norm(xy(z)) > 1e-12 {
            return Err("keep the smaller cylinder inside the stock width and its center crossing between the two caps".into());
        }
        if !common && h - r * stretch <= lo + EPS && h + r * stretch >= hi - EPS {
            return Err("cut spans both caps at the center; leave a connected web".into());
        }
        let mut c = Self {
            frame,
            radius,
            r,
            d,
            h,
            slope,
            stretch,
            ends: a.z,
            common,
            knots: vec![-radius, d - r, d + r, radius],
        };
        let height = c.partition()?;
        if common {
            model.height = height.map(|v| frame.origin[2] + z[2] * v);
            model.height.sort_by(f64::total_cmp);
        }
        if clear {
            return Ok(false);
        }
        let extent = radius * stretch + r * slope.abs();
        let center = -y * stretch;
        if center - extent <= b.z[0] + EPS || center + extent >= b.z[1] - EPS {
            return Err("extend the tilted cutter beyond the stock on both sides".into());
        }
        let volume = c.volume();
        model.volume = if common {
            volume
        } else {
            model.volume - volume
        };
        model.bores[1].trunk = Some(0);
        model.clip = Some(Box::new(c));
        Ok(true)
    }

    fn half(&self, x: f64) -> f64 {
        self.stretch * span(self.r, x - self.d)
    }
    fn level(&self, x: f64, side: bool, upper: bool) -> f64 {
        self.h + sign(side) * self.slope * span(self.radius, x) + sign(upper) * self.half(x)
    }

    // Each of the four height arcs has one extremum. At a stationary
    // point (x-d)/r = +/- cos(angle)*x/sqrt(R²-sin²(angle)*x²).
    // The inner circle lies strictly inside the outer projection.
    fn partition(&mut self) -> Result<[f64; 2]> {
        let mut roots = vec![];
        let mut bounds = [self.h; 2];
        let ends = [self.d - self.r, self.d + self.r];
        let tangent = "drill grazes a cap or its rim; change the elevation or angle";
        for side in [false, true] {
            for upper in [false, true] {
                let k = sign(side) * sign(upper) * self.slope / self.stretch;
                let mid = bisect(ends, |x| {
                    x - self.d + k * self.r * x / span(self.radius, x / self.stretch)
                });
                let at = |x| self.level(x, side, upper);
                let peak = at(mid);
                if upper {
                    bounds[1] = bounds[1].max(peak)
                } else {
                    bounds[0] = bounds[0].min(peak)
                }
                for cap in self.ends {
                    if (peak - cap).abs() < EPS {
                        return Err(tangent.into());
                    }
                    for end in ends {
                        if (at(end) - cap).abs() < EPS {
                            return Err(tangent.into());
                        }
                        if (at(end) > cap) != (peak > cap) {
                            let root = bisect([mid, end], |x| at(x) - cap);
                            if (end - root).abs() < EPS {
                                return Err(tangent.into());
                            }
                            roots.push(root)
                        }
                    }
                }
            }
        }
        self.knots.extend(roots);
        self.knots.sort_by(f64::total_cmp);
        self.knots.dedup_by(|a, b| (*a - *b).abs() < 1e-12);
        Ok([bounds[0].max(self.ends[0]), bounds[1].min(self.ends[1])])
    }

    fn volume(&self) -> f64 {
        let angle = |x: f64| ((x - self.d) / self.r).clamp(-1., 1.).asin();
        let area = |t: f64| {
            let x = self.d + self.r * t.sin();
            let a = span(self.radius, x);
            let rise = a * self.slope.abs();
            let half = self.r * t.cos();
            let g = half * self.stretch;
            // Integral of max(0, height above a cap) across the stock.
            let above = |z: f64| {
                if z >= rise {
                    2. * a * z
                } else if z <= -rise {
                    0.
                } else {
                    a * (z + rise).powi(2) / (2. * rise)
                }
            };
            let over = |cap| above(self.h - cap + g) - above(self.h - cap - g);
            half * (over(self.ends[0]) - over(self.ends[1]))
        };
        let inner = &self.knots[1..self.knots.len() - 1];
        inner
            .windows(2)
            .map(|w| {
                let lo = angle(w[0]);
                let step = (angle(w[1]) - lo) / 16.;
                (0..16)
                    .map(|i| {
                        crate::turn::integrate(
                            lo + i as f64 * step,
                            lo + (i + 1) as f64 * step,
                            area,
                        )
                    })
                    .sum::<f64>()
            })
            .sum()
    }
}
fn bisect([mut a, mut b]: [f64; 2], f: impl Fn(f64) -> f64) -> f64 {
    let side = f(a) > 0.;
    for _ in 0..55 {
        let x = (a + b) * 0.5;
        if (f(x) > 0.) == side {
            a = x
        } else {
            b = x
        }
    }
    (a + b) * 0.5
}

// Each visible edge belongs to two faces. The stock and tool are split
// into two half cylinders so no curve crosses a periodic seam.
#[derive(Clone, Copy)]
pub(crate) struct Edge {
    pub faces: [Face; 2],
    pub ends: [Point; 2],
}
pub(crate) type Wire = Vec<(usize, bool)>;
pub(crate) struct Skin {
    pub face: Face,
    pub loops: Vec<Wire>,
}

impl Clip {
    fn point(&self, [a, b]: [Face; 2], x: f64) -> Point {
        let y = match a {
            Side(s) => sign(s) * span(self.radius, x),
            Drill(s) => {
                (self.ends[usize::from(b == Cap(true))] - self.h - sign(s) * self.half(x))
                    / self.slope
            }
            _ => unreachable!(),
        };
        let z = match b {
            Drill(s) => self.h + self.slope * y + sign(s) * self.half(x),
            Cap(k) => self.ends[k as usize],
            _ => unreachable!(),
        };
        [x, y, z]
    }

    pub fn edges(&self) -> Vec<Edge> {
        let mut arcs: Vec<Edge> = vec![];
        for w in self.knots.windows(2) {
            let x = (w[0] + w[1]) * 0.5;
            let mut add = |faces| {
                let last = self.point(faces, w[1]);
                if let Some(e) = arcs
                    .iter_mut()
                    .find(|e| e.faces == faces && e.ends[1][0] == w[0])
                {
                    e.ends[1] = last;
                } else {
                    arcs.push(Edge {
                        faces,
                        ends: [self.point(faces, w[0]), last],
                    })
                }
            };
            let cutting = (x - self.d).abs() < self.r;
            for s in [false, true] {
                for k in [false, true] {
                    let z = self.ends[k as usize];
                    let inside = cutting
                        && (z - self.h - self.slope * sign(s) * span(self.radius, x)).abs()
                            < self.half(x);
                    if inside == self.common {
                        add([Side(s), Cap(k)])
                    }
                    if cutting {
                        let v = self.level(x, s, k);
                        if v > self.ends[0] && v < self.ends[1] {
                            add([Side(s), Drill(k)])
                        }
                        let pair = [Drill(s), Cap(k)];
                        if self.slope != 0. && self.point(pair, x)[1].abs() < span(self.radius, x) {
                            add(pair)
                        }
                    }
                }
            }
        }
        let mut line = |faces, ends| arcs.push(Edge { faces, ends });
        for right in [false, true] {
            let dir = sign(right);
            if !self.common {
                line(
                    [Side(!right), Side(right)],
                    self.ends.map(|z| [dir * self.radius, 0., z]),
                )
            }
            let x = self.d + dir * self.r;
            let a = span(self.radius, x);
            let z = |y: f64| (self.h + self.slope * y).clamp(self.ends[0], self.ends[1]);
            let ends = [-a, a].map(|y| {
                let v = z(y);
                [
                    x,
                    if self.slope == 0. {
                        y
                    } else {
                        (v - self.h) / self.slope
                    },
                    v,
                ]
            });
            let top = right == self.common;
            line([Drill(top), Drill(!top)], ends);
            // A perpendicular tool meets a cap in lines at constant X.
            if self.slope == 0. {
                for (k, &z) in self.ends.iter().enumerate() {
                    if (z - self.h).abs() < self.r {
                        let x = self.d + dir * span(self.r, z - self.h);
                        let a = span(self.radius, x);
                        let mut faces = [Drill(k == 1), Cap(k == 1)];
                        if (k == 1) == top {
                            faces.reverse()
                        }
                        line(faces, [-a, a].map(|y| [x, y, z]));
                    }
                }
            }
        }
        arcs
    }

    // Follow the positive boundary of each face. An increasing X trace
    // follows the first face when (normal_a × normal_b).x is positive.
    // The straight seams above already have their incident faces in order.
    pub fn skins(&self, edges: &[Edge]) -> Result<Vec<Skin>> {
        let mut wires = BTreeMap::<Face, Wire>::new();
        for (i, e) in edges.iter().enumerate() {
            let forward = if e.line() {
                true
            } else {
                match e.faces {
                    [Side(s), Cap(k)] => s == k,
                    [Side(s), Drill(t)] => (s == t) == self.common,
                    [Drill(t), Cap(k)] => ((t == k) == self.common) == (self.slope < 0.),
                    _ => unreachable!(),
                }
            };
            for (j, face) in e.faces.into_iter().enumerate() {
                wires
                    .entry(face)
                    .or_default()
                    .push((i, forward == (j == 0)));
            }
        }
        let mut out = vec![];
        for (face, mut pending) in wires {
            let point = |(i, f): (usize, bool), end: bool| edges[i].ends[usize::from(f == end)];
            let mut loops = vec![];
            while let Some(first) = pending.pop() {
                let mut ring = vec![first];
                let mut end = point(first, true);
                let near = |p, q| magnitude(sub3(p, q)) < EPS;
                while !near(end, point(first, false)) {
                    let j = pending
                        .iter()
                        .position(|&link| near(point(link, false), end))
                        .ok_or("opening meets the cap too close to a seam")?;
                    let next = pending.swap_remove(j);
                    end = point(next, true);
                    ring.push(next);
                }
                let outer = ring
                    .iter()
                    .any(|&(i, _)| matches!(edges[i].faces, [Side(_), Cap(_)]));
                loops.push((!outer, ring));
            }
            loops.sort_by_key(|a| a.0);
            if loops.iter().filter(|l| !l.0).count() > 1 {
                // A slot across a flat end leaves two separate planar faces.
                for (_, ring) in loops {
                    out.push(Skin {
                        face,
                        loops: vec![ring],
                    })
                }
            } else {
                out.push(Skin {
                    face,
                    loops: loops.into_iter().map(|(_, r)| r).collect(),
                })
            }
        }
        Ok(out)
    }
}
impl Edge {
    pub fn line(&self) -> bool {
        self.ends[0][0] == self.ends[1][0]
    }
    pub fn at_x(&self, c: &Clip, x: f64) -> Point {
        c.frame.point(c.point(self.faces, x))
    }
    pub fn at(&self, c: &Clip, t: f64) -> Point {
        let [a, b] = self.ends;
        if self.line() {
            return c.frame.point(advance(a, sub3(b, a), t));
        }
        // Use the angular parameter of the smaller circle for the joint.
        let (d, r) = if self.faces.contains(&Drill(true)) || self.faces.contains(&Drill(false)) {
            (c.d, c.r)
        } else {
            (0., c.radius)
        };
        let angle = |p: Point| ((p[0] - d) / r).clamp(-1., 1.).acos();
        let x = if t == 0. {
            a[0]
        } else if t == 1. {
            b[0]
        } else {
            d + r * (angle(a) * (1. - t) + angle(b) * t).cos()
        };
        self.at_x(c, x)
    }
}
