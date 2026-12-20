//! At constant transverse y the walls of a stepped sleeve and the two
//! sides of each drill are straight lines in x,z. Only their ordering
//! changes at a corner. Carry the two intersecting lines at each endpoint
//! so the mesh and STEP evaluate the same curve between events.
use super::*;
use Rail::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Rail {
    Wall(f64),
    // z = a + m*x + q*sqrt(r²-y²). A level ledge has m = q = 0.
    Line(f64, f64, f64),
}
impl Rail {
    fn meet(self, other: Self, [y, h]: Rz) -> Rz {
        match (self, other) {
            (Wall(r), Line(a, m, q)) | (Line(a, m, q), Wall(r)) => {
                let x = axial(r, y);
                [x, a + m * x + q * h]
            }
            (Line(a, m, q), Line(b, n, p)) => {
                let x = (b - a + (p - q) * h) / (m - n);
                [x, a + m * x + q * h]
            }
            _ => unreachable!(),
        }
    }
    pub fn tool(self) -> bool {
        matches!(self, Line(_, _, q) if q != 0.)
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Strip {
    pub surface: Rail,
    pub ends: [Rail; 2],
    pub r: f64,
    pub angles: [f64; 2],
    pub breaks: [Option<f64>; 2],
}
impl Strip {
    fn section(self, t: f64) -> [Rz; 2] {
        let (s, c) = t.sin_cos();
        self.ends
            .map(|e| self.surface.meet(e, [self.r * s, self.r * c]))
    }
    pub fn at(self, u: f64, v: f64) -> Point {
        let [a, b] = self.angles;
        let t = a + (b - a) * u;
        let [p, q] = self.section(t);
        let f = |i: usize| p[i] + v * (q[i] - p[i]);
        [f(0), self.r * t.sin(), f(1)]
    }
}
fn stock(b: Band) -> Rail {
    if b.a[0] == b.b[0] {
        Wall(b.a[0])
    } else {
        Line(b.a[1], 0., 0.)
    }
}
fn segments(bands: &[Band], cuts: &[Rail], r: f64, angles: [f64; 2]) -> Vec<Strip> {
    let (s, c) = ((angles[0] + angles[1]) * 0.5).sin_cos();
    let yh = [r * s, r * c];
    let mut out = vec![];
    let inside = |[x, z]: Rz| {
        bands
            .iter()
            .filter(|b| (b.a[1] > z) != (b.b[1] > z) && axial(b.a[0], yh[0]) > x)
            .count()
            % 2
            == 1
    };
    let mut clip = |surface: Rail, mut nodes: Vec<Rail>, axis: usize, forward: bool| {
        let at = |e: Rail| surface.meet(e, yh);
        nodes.sort_by(|&a, &b| at(a)[axis].total_cmp(&at(b)[axis]));
        if !forward {
            nodes.reverse()
        }
        for pair in nodes.windows(2) {
            let ends = [pair[0], pair[1]];
            let [p, q] = ends.map(at);
            let mid = [(p[0] + q[0]) * 0.5, (p[1] + q[1]) * 0.5];
            if surface.tool() && !inside(mid) {
                continue;
            }
            if cuts.iter().any(|&e| {
                matches!(e, Line(z, m, k) if k > 0.
                    && !matches!(surface, Line(_, n, _) if n == m)
                    && (mid[1] - z - m * mid[0]).abs() < k * yh[1])
            }) {
                continue;
            }
            let mut strip = Strip {
                surface,
                ends,
                r,
                angles,
                breaks: [None; 2],
            };
            // At a reentrant shoulder one generator can meet two faces.
            if let Line(z, m, q) = surface {
                if q != 0. {
                    strip.breaks = angles.map(|t| {
                        let [a, b] = strip.section(t);
                        bands.iter().find_map(|wall| {
                            let [radius, h] = wall.a;
                            let x = axial(radius, r * t.sin());
                            let u = (x - a[0]) / (b[0] - a[0]);
                            ((h - z - m * x - q * r * t.cos()).abs() < 1e-8
                                && u > 1e-8
                                && u < 1. - 1e-8)
                                .then_some(u)
                        })
                    });
                }
            }
            out.push(strip)
        }
    };
    let mut hits = vec![vec![]; cuts.len()];
    let n = bands.len();
    for (i, &b) in bands.iter().enumerate() {
        let wall = stock(b);
        let ends = [stock(bands[(i + n - 1) % n]), stock(bands[(i + 1) % n])];
        let axis = usize::from(matches!(wall, Wall(_)));
        let [a, b] = ends.map(|e| wall.meet(e, yh)[axis]);
        let mut nodes = ends.to_vec();
        for (j, &tool) in cuts.iter().enumerate() {
            let x = wall.meet(tool, yh)[axis];
            if x > a.min(b) && x < a.max(b) {
                nodes.push(tool);
                hits[j].push(wall)
            }
        }
        clip(wall, nodes, axis, b > a)
    }
    for (&tool, mut nodes) in cuts.iter().zip(hits) {
        let Line(_, m, k) = tool else { unreachable!() };
        nodes.extend(
            cuts.iter()
                .copied()
                .filter(|o| matches!(*o, Line(_, n, _) if n != m)),
        );
        clip(tool, nodes, 0, k > 0.)
    }
    out
}
impl Pattern {
    pub(super) fn sections(&self, bands: &[Band], volume: &mut f64) -> Result<Network> {
        let error = "inclined intersections need clear centered bores in stepped annular stock";
        let r = self.cuts[0].diameter.positive("drill diameter")?.mm() / 2.;
        let inner = bands.iter().map(|b| b.a[0]).fold(f64::INFINITY, f64::min);
        let outer = bands.iter().map(|b| b.a[0]).fold(0., f64::max);
        let top = bands.iter().map(|b| b.a[1]).fold(0., f64::max);
        if inner <= r + CLEAR
            || !bands
                .iter()
                .any(|b| b.a == [inner, top] && b.b == [inner, 0.])
            || bands.iter().any(|b| b.center.is_some() || b.conical())
        {
            return Err(error.into());
        }
        let mut patches = vec![];
        let mut split = 0;
        let mut removed = 0.;
        // Order simultaneous cuts by their dimensions for reproducible edges.
        let mut bores = self.cuts.clone();
        bores.sort_unstable();
        for dir in [1., -1.] {
            let mut cuts = vec![];
            let mut events = vec![0., FRAC_PI_2];
            for cut in &bores {
                let z = cut.z.mm();
                let m = -dir * f64::from(cut.tilt).to_radians().tan();
                let sec = m.hypot(1.);
                let reach =
                    (if self.cuts.len() == 1 { inner } else { outer }) * m.abs() + sec * r + CLEAR;
                if z <= reach || top - z <= reach {
                    return Err(error.into());
                }
                cuts.extend([Line(z, m, sec), Line(z, m, -sec)]);
                for b in bands {
                    let [radius, h] = b.a;
                    let d = h - z;
                    // Solve the drill equation at the stock corner.
                    let x = sec * (radius * radius - r * r + d * d).sqrt() - m * d;
                    let gap = ((d - m * radius).abs() / sec - r).abs();
                    if gap < CLEAR || (d - m * axial(radius, r)).abs() < CLEAR {
                        return Err("inclined cut grazes a shoulder".into());
                    }
                    if x < radius {
                        events.push((axial(radius, x) / r).min(1.).asin())
                    }
                }
            }
            if let [Line(a, m, p), _, Line(b, n, q), _] = cuts[..] {
                // Keep the entire lens inside one uninterrupted wall. Then no
                // three-way intersection with the stock can change ordering.
                let x = ((a - b) / (m - n)).abs();
                let w = r * (p + q) / (m - n).abs() + CLEAR;
                let radial = (x + w).hypot(r);
                if bands.len() != 4 || x - w <= inner || radial >= outer {
                    return Err("inclined bores must cross inside one wall with clearance".into());
                }
            }
            events.sort_by(f64::total_cmp);
            for ab in events.windows(2) {
                if (ab[1] - ab[0]) * r < 1e-6 {
                    return Err("coincident shoulder events".into());
                }
                let strips = segments(bands, &cuts, r, [ab[0], ab[1]]);
                let area = |t: f64| {
                    let y = r * t.sin();
                    let before: f64 = bands
                        .iter()
                        .map(|b| axial(b.a[0], y) * (b.b[1] - b.a[1]))
                        .sum();
                    let after: f64 = strips
                        .iter()
                        .map(|e| {
                            let [p, q] = e.section(t);
                            (p[0] + q[0]) * 0.5 * (q[1] - p[1])
                        })
                        .sum();
                    (before - after) * r * t.cos()
                };
                removed += 2. * integrate(ab[0], ab[1], area);
                patches.extend(strips.into_iter().map(Slice))
            }
            for &b in bands {
                let rail = stock(b);
                let axis = usize::from(matches!(rail, Wall(_)));
                let mut knots = [0.; 2];
                let [a, end] = [b.a, b.b].map(|[x, z]| [axial(x, r), z][axis]);
                for (k, tool) in knots.iter_mut().zip(cuts.iter().step_by(2)) {
                    let t = (rail.meet(*tool, [r, 0.])[axis] - a) / (end - a);
                    if t > 0. && t < 1. {
                        *k = t
                    }
                }
                knots.sort_by(f64::total_cmp);
                patches.push(Border(b, r, knots))
            }
            if dir > 0. {
                split = patches.len()
            }
        }
        *volume -= removed;
        Ok(Network {
            pattern: self.clone(),
            beta: FRAC_PI_2,
            patches,
            split: Some(split),
        })
    }
}
