//! A local through-the-wall projection. Carry the tool in X,Z and evaluate
//! both lips on the original rails, independently of tessellation.
use super::*;
mod entrance;
mod mesh;
mod sheet;
#[derive(Clone, Default)]
pub(super) struct Link {
    entry: Option<(u32, usize)>,
    ends: [Vec<u32>; 2],
}
#[derive(Default)]
pub(super) struct Seams {
    pub(super) walls: Vec<Link>,
    flanks: Vec<[u32; 2]>,
}
const EPS: f64 = 1e-7;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Pocket {
    pub through: bool,
    pub edge: usize,
    pub width: usize,
    pub lift: Option<f64>,
    pub spans: std::ops::Range<usize>,
    pub right: Pair,
    pub rows: Vec<Point>, // z, left, right in the cutter frame
    floor: f64,
    pub radius: f64,
    offsets: Vec<Pair>,
}

fn interpolate([z0, a, b]: Point, [z1, c, d]: Point, z: f64) -> Point {
    let t = (z - z0) / (z1 - z0);
    [z, a + (c - a) * t, b + (d - b) * t]
}

// Two rising chains. Check their ordering at the union of their knots,
// which is sufficient for straight edges. Include host seams for STEP.
fn slices(points: &[[Length; 2]], host: &[Vec<Point>]) -> Result<Vec<Point>> {
    let fail = "pocket needs a CCW opening with flat top and bottom and two rising sides";
    if !(4..=MAX_CORNERS).contains(&points.len()) {
        return Err(fail.into());
    }
    let mut p: Vec<_> = points.iter().map(|p| p.map(Length::mm)).collect();
    let start = (0..p.len())
        .min_by(|&a, &b| {
            p[a][1]
                .total_cmp(&p[b][1])
                .then(p[a][0].total_cmp(&p[b][0]))
        })
        .unwrap();
    p.rotate_left(start);
    let top = p
        .windows(2)
        .position(|a| a[0][1] == a[1][1] && a[0][0] > a[1][0])
        .ok_or(fail)?;
    if top < 2 || top + 1 >= p.len() || p[0][1] != p[1][1] {
        return Err(fail.into());
    }
    p.push(p[0]);
    p[top + 1..].reverse();
    let chains = [&p[top + 1..], &p[1..=top]];
    if chains
        .iter()
        .any(|s| s.windows(2).any(|a| a[1][1] - a[0][1] < 1e-6))
    {
        return Err(fail.into());
    }
    let mut zs: Vec<_> = p.iter().map(|v| v[1]).collect();
    zs.extend(
        host.iter()
            .map(|row| row[0][2])
            .filter(|&z| z > p[0][1] && z < p[top][1]),
    );
    zs.sort_by(f64::total_cmp);
    zs.dedup();
    zs.into_iter()
        .map(|z| {
            let [l, r] = chains.map(|chain| {
                let i = chain.partition_point(|a| a[1] < z).max(1);
                let ([x, y], [u, v]) = (chain[i - 1], chain[i]);
                x + (u - x) * (z - y) / (v - y)
            });
            if r - l < 0.001 {
                return Err(fail.into());
            }
            Ok([z, l, r])
        })
        .collect()
}

impl Pocket {
    pub(super) fn range(cuts: &[Self]) -> Pair {
        [
            cuts.iter()
                .map(|q| q.limits()[0])
                .fold(f64::INFINITY, f64::min),
            cuts.iter()
                .map(|q| q.limits()[1])
                .fold(f64::NEG_INFINITY, f64::max),
        ]
    }
    fn local(&self, [x, y, _]: Point) -> Pair {
        let [c, s] = self.right;
        [x * c + y * s, y * c - x * s]
    }

    pub fn index(&self, i: usize, n: usize) -> Option<usize> {
        let k = (n + i - self.edge) % n;
        (k < self.width).then_some(k)
    }
    // Height is affine even on a fair rail. Work in cutter coordinates
    // throughout, including where the visible chain wraps past corner zero.
    fn rail(&self, r: &Route, k: usize, z: f64) -> Pair {
        let Source::Sections(rows) = r.source() else {
            unreachable!()
        };
        let i = rows.partition_point(|row| row[0][2] < z).max(1) - 1;
        let t = i as f64 + (z - rows[i][0][2]) / (rows[i + 1][0][2] - rows[i][0][2]);
        let [x, y] = self.local(r.station(rows, t, (self.edge + k) % rows[0].len()));
        [x, y - self.lift.unwrap_or(0.)]
    }
    fn point(&self, [x, y]: Pair, z: f64) -> Point {
        let [c, s] = self.right;
        [x * c - y * s, x * s + y * c, z]
    }
    pub fn ray(&self, r: &Route, x: f64, z: f64) -> [Point; 2] {
        let (mut i, mut j) = (0, self.width);
        while i + 1 < j {
            let k = (i + j) / 2;
            if self.rail(r, k, z)[0] < x {
                i = k
            } else {
                j = k
            }
        }
        let [[u, v], [a, b]] = [i, j].map(|k| self.rail(r, k, z));
        [v + (b - v) * (x - u) / (a - u), self.floor].map(|y| self.point([x, y], z))
    }
    pub fn between<'a>(
        &'a self,
        r: &'a Route,
        l: f64,
        h: f64,
        z: f64,
    ) -> impl DoubleEndedIterator<Item = Point> + 'a {
        (1..self.width)
            .map(move |i| self.rail(r, i, z))
            .filter(move |p| p[0] > l.min(h) + EPS && p[0] < l.max(h) - EPS)
            .map(move |p| self.point(p, z))
    }
    pub fn xz(&self, i: usize) -> Pair {
        let n = self.rows.len();
        if i < n {
            [self.rows[i][2], self.rows[i][0]]
        } else {
            let [z, x, _] = self.rows[2 * n - 1 - i];
            [x, z]
        }
    }
    // Offset the original tool. Extra stations introduced by the host or
    // the opposite chain must keep their fraction along a straight edge.
    // Otherwise a short subdivided edge can invert during the round.
    fn inset(&mut self) -> Result<f64> {
        let r = self.radius;
        if r == 0. {
            return Ok(0.);
        }
        if r < 0.001 {
            return Err("floor fillet must be at least 1 um".into());
        }
        let n = 2 * self.rows.len();
        let p = |i| self.xz(i % n);
        let edge = |i, j| {
            let ([x, z], [a, b]) = (p(i), p(j));
            [a - x, b - z]
        };
        let mut v = vec![[0.; 2]; n];
        let mut corners = vec![];
        for (i, d) in v.iter_mut().enumerate() {
            let normal = |j| {
                let [x, z] = edge(j, j + 1);
                let l = x.hypot(z);
                [-z / l, x / l]
            };
            let ([a, b], [c, e]) = (normal(i + n - 1), normal(i));
            let turn = a * e - b * c;
            let w = 1. + a * c + b * e;
            if turn < -1e-9 || w < 1e-8 {
                return Err("floor fillet needs a convex opening".into());
            }
            if turn > 1e-9 {
                *d = [r * (a + c) / w, r * (b + e) / w];
                corners.push(i);
            }
        }
        let (mut length, mut loss) = (0., 0.);
        let mut limit = f64::INFINITY;
        corners.push(n);
        for pair in corners.windows(2) {
            let (i, j) = (pair[0], pair[1]);
            let [x, z] = edge(i, j);
            let l = x.hypot(z);
            let ([a, b], [c, e]) = (v[i], v[j % n]);
            let shrink = ((a - c) * x + (b - e) * z) / l;
            // The miter setback scales linearly with the radius.
            // Even a wide opening can have a very short tangent edge.
            if shrink > 0. {
                limit = limit.min((l - 0.0001).max(0.) * r / shrink);
            }
            length += l;
            loss += shrink;
            for (k, offset) in v.iter_mut().enumerate().take(j).skip(i + 1) {
                let [u, t] = edge(i, k);
                let f = u.hypot(t) / l;
                *offset = [a + (c - a) * f, b + (e - b) * f];
            }
        }
        if r >= limit {
            return Err(format!("floor fillet collapses an edge near {limit:.4} mm. Use a smaller fillet or lengthen short flats in the opening"));
        }
        self.offsets = v;
        // Perimeter decreases linearly with the inset until a side
        // collapses. Integrate that area loss along a quarter circle.
        Ok(r * r * (length * (1. - PI / 4.) - loss * (5. / 6. - PI / 4.)))
    }
    pub fn bend(&self, i: usize, [cos, sin]: Pair) -> Point {
        let [mut x, mut z] = self.xz(i);
        if self.radius > 0. {
            let [dx, dz] = self.offsets[i];
            x += dx * (1. - cos);
            z += dz * (1. - cos);
        }
        let [c, s] = self.right;
        let y = self.floor - self.radius * (1. - sin);
        [c * x - s * y, s * x + c * y, z]
    }
    pub fn steps(&self, n: usize, sag: Option<f64>) -> Result<usize> {
        if self.radius == 0. {
            return Ok(0);
        }
        let Some(err) = sag else { return Ok(n / 4) };
        let r = self
            .offsets
            .iter()
            .map(|[x, z]| x.hypot(*z))
            .fold(self.radius, f64::max);
        let count = (PI / 4. / (1. - (err / r).min(1.)).acos()).ceil() as usize;
        if count > 128 {
            return Err("floor fillet exceeds 128 arc segments".into());
        }
        Ok(count)
    }
    fn volume(&self, r: &Route) -> f64 {
        self.rows
            .windows(2)
            .map(|w| {
                crate::turn::integrate(w[0][0], w[1][0], |z| {
                    let [_, l, h] = interpolate(w[0], w[1], z);
                    // The depth function is piecewise affine across a
                    // section. Integrate each crossed strip exactly in X.
                    let mut a = self.local(self.ray(r, l, z)[0]);
                    let mut area = 0.;
                    for p in self.between(r, l, h, z).chain([self.ray(r, h, z)[0]]) {
                        let b = self.local(p);
                        area += (b[0] - a[0]) * (self.floor - 0.5 * (a[1] + b[1]));
                        a = b;
                    }
                    area
                })
            })
            .sum()
    }
}

pub(super) fn cut(
    mut r: Route,
    angle: i16,
    depth: Option<f64>,
    radius: f64,
    lift: Option<f64>,
    outlines: &[Vec<[Length; 2]>],
) -> Result<Route> {
    let Source::Sections(host) = r.source() else {
        unreachable!()
    };
    if !(1..=16).contains(&outlines.len()) {
        return Err("use 1 to 16 bounded openings".into());
    }
    let (s, c) = f64::from(checked_degrees(angle)?).to_radians().sin_cos();
    let strips = outlines
        .iter()
        .map(|p| slices(p, host))
        .collect::<Result<Vec<_>>>()?;
    let lo = strips.iter().map(|p| p[0][0]).fold(f64::INFINITY, f64::min);
    let hi = strips
        .iter()
        .map(|p| p.last().unwrap()[0])
        .fold(f64::NEG_INFINITY, f64::max);
    if lo <= host[0][0][2] || hi >= host.last().unwrap()[0][2] {
        return Err("keep pocket strictly between the loft caps".into());
    }
    // Include the adjacent face when an opening ends exactly at a knot.
    // Otherwise the inner STEP wire touches the outer wire of its face.
    let spans = host.partition_point(|v| v[0][2] < lo) - 1..host.partition_point(|v| v[0][2] <= hi);
    let mut cuts = strips
        .into_iter()
        .map(|rows| Pocket {
            through: depth.is_none(),
            edge: 0,
            width: 0,
            lift,
            spans: spans.clone(),
            right: [c, s],
            // For a through cut the two signed integrals cancel at any reference depth.
            floor: depth.unwrap_or_default(),
            radius,
            offsets: vec![],
            rows,
        })
        .collect::<Vec<_>>();
    let (edge, width) = entrance::locate(&r, host, &cuts)?;
    for q in &mut cuts {
        (q.edge, q.width) = (edge, width);
        q.split(&r)?;
    }
    if cuts.len() > 1 {
        sheet::separate(&cuts)?;
    }
    if depth.is_none() {
        // Turn the frame half a revolution. The entry and exit keep the
        // same tool on the same world-space projection line.
        let mut rear = cuts.clone();
        for q in &mut rear {
            q.right = [-c, -s];
            for [_, l, h] in &mut q.rows {
                (*l, *h) = (-*h, -*l)
            }
        }
        let (other, w) = entrance::locate(&r, host, &rear)?;
        // Over the entire tool the simple loft section has exactly
        // one increasing and one decreasing visible chain. The exit
        // is always behind the entrance, even when the wall bends.
        for (a, b) in cuts.iter_mut().zip(&mut rear) {
            (b.edge, b.width) = (other, w);
            b.split(&r)?;
            // Both sides include the union of the crossing events.
            a.rows = b.rows.iter().map(|&[z, l, h]| [z, -h, -l]).collect();
        }
        cuts.extend(rear);
    }
    let mut removed = 0.;
    for q in &mut cuts {
        let returned = q.inset()?;
        removed += q.volume(&r) - returned;
    }
    if let Some(delta) = lift {
        r.extent += delta.abs();
        r.volume = removed;
    } else {
        r.volume -= removed;
    }
    r.pockets = cuts.into_boxed_slice();
    Ok(r)
}

impl Route {
    pub(crate) fn sheets(&self) -> [&[Pocket]; 2] {
        let q = &self.pockets;
        let n = if q.first().is_some_and(|p| p.through) {
            q.len() / 2
        } else {
            q.len()
        };
        [&q[..n], &q[n..]]
    }
    /// Through tools are reported once in the entrance frame.
    pub fn piercings(&self) -> impl Iterator<Item = (Pair, &[Point])> {
        self.sheets()[0]
            .iter()
            .filter(|q| q.through)
            .map(|q| (q.right, q.rows.as_slice()))
    }
    /// Local direction across the opening, floor depth coordinate, fillet radius and
    /// piecewise-linear tool sections in (height, left, right) order.
    pub fn pocket(&self) -> Option<(Pair, f64, f64, &[Point])> {
        self.pockets
            .first()
            .filter(|q| self.pockets.len() == 1 && q.lift.is_none())
            .map(|q| (q.right, q.floor, q.radius, q.rows.as_slice()))
    }
    /// Each opening on the trimmed sheet, in declaration order.
    pub fn pockets(&self) -> impl Iterator<Item = (Pair, f64, f64, &[Point])> {
        self.pockets
            .iter()
            .filter(|q| q.lift.is_none() && !q.through)
            .map(|q| (q.right, q.floor, q.radius, q.rows.as_slice()))
    }
    /// Cutter frame and local outline of a surface-derived insert.
    pub fn inlay(&self) -> Option<(Pair, f64, f64, &[Point])> {
        let q = self.pockets.first()?;
        Some((q.right, q.floor, q.lift?, q.rows.as_slice()))
    }
}
