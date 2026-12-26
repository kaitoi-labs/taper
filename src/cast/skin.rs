//! Prototype. A melted shape as a few bicubic B-spline faces instead of
//! facets. A coarse block copy of the shape supplies the face layout, its
//! corners are kept few, and the layout is then relaxed onto the exact
//! distance field. Neighbouring faces share one curve on every edge.
use super::*;
use std::collections::{BTreeMap, HashMap, HashSet};

fn unit(a: Point) -> Point {
    let n = norm2(a).sqrt();
    if n > 0. {
        scale(a, 1. / n)
    } else {
        a
    }
}
fn mix(a: Point, b: Point, t: f64) -> Point {
    add(a, scale(sub(b, a), t))
}

// ---- Exact signed distance to the source solids ----
/// Two children side by side. A child with the top bit set is a face.
struct Node {
    lo: [[f64; 2]; 3],
    hi: [[f64; 2]; 3],
    child: [u32; 2],
}
const FACE: u32 = 1 << 31;
struct Soup {
    faces: Vec<([Point; 3], Point)>,
    nodes: Vec<Node>,
    root: u32,
    lo: Point,
    hi: Point,
}
#[inline]
fn closest(&[a, b, c]: &[Point; 3], p: Point) -> Point {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0. && d2 <= 0. {
        return a;
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0. && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0. && d1 >= 0. && d3 <= 0. {
        return add(a, scale(ab, d1 / (d1 - d3)));
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0. && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0. && d2 >= 0. && d6 <= 0. {
        return add(a, scale(ac, d2 / (d2 - d6)));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0. && d4 - d3 >= 0. && d5 - d6 >= 0. {
        return add(b, scale(sub(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6))));
    }
    let s = 1. / (va + vb + vc);
    add(a, add(scale(ab, vb * s), scale(ac, vc * s)))
}
impl Soup {
    fn new(mesh: &Mesh) -> Self {
        let mut faces: Vec<_> = mesh
            .faces
            .iter()
            .filter_map(|f| {
                let t = f.map(|i| mesh.vertices[i as usize]);
                let n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
                (norm2(n) > 0.).then(|| (t, unit(n)))
            })
            .collect();
        let mut nodes = vec![];
        let n = faces.len();
        let (root, lo, hi) = Self::split(&mut nodes, &mut faces, 0, n);
        Self {
            faces,
            nodes,
            root,
            lo,
            hi,
        }
    }
    fn split(
        nodes: &mut Vec<Node>,
        f: &mut [([Point; 3], Point)],
        at: usize,
        n: usize,
    ) -> (u32, Point, Point) {
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for p in f.iter().flat_map(|t| t.0) {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        if n <= 1 {
            return (at as u32 | FACE, lo, hi);
        }
        // Split along the widest spread of face centers. Long slivers can
        // share a center along the longest side of their box.
        let c = |t: &([Point; 3], Point), k: usize| t.0[0][k] + t.0[1][k] + t.0[2][k];
        let wide = |k: usize| {
            let v = || f.iter().map(|t| c(t, k));
            v().fold(f64::NEG_INFINITY, f64::max) - v().fold(f64::INFINITY, f64::min)
        };
        let wide = [0, 1, 2].map(wide);
        let k = (0..3).max_by(|&i, &j| wide[i].total_cmp(&wide[j])).unwrap();
        f.select_nth_unstable_by(n / 2, |a, b| c(a, k).total_cmp(&c(b, k)));
        let id = nodes.len();
        nodes.push(Node {
            lo: [[0.; 2]; 3],
            hi: [[0.; 2]; 3],
            child: [0; 2],
        });
        let (a, b) = f.split_at_mut(n / 2);
        let sides = [
            Self::split(nodes, a, at, n / 2),
            Self::split(nodes, b, at + n / 2, n - n / 2),
        ];
        for (side, (child, lo, hi)) in sides.into_iter().enumerate() {
            nodes[id].child[side] = child;
            for k in 0..3 {
                nodes[id].lo[k][side] = lo[k];
                nodes[id].hi[k][side] = hi[k];
            }
        }
        (id as u32, lo, hi)
    }
    // Distance to the box around everything.
    fn gap(&self, p: Point) -> f64 {
        let d = [0, 1, 2].map(|k| (self.lo[k] - p[k]).max(p[k] - self.hi[k]).max(0.));
        norm2(d).sqrt()
    }
    /// Signed distance and its gradient. `seat` is the face nearest to an
    /// earlier point. It only narrows the search and never changes the result.
    fn signed(&self, p: Point, seat: &mut u32) -> (f64, Point) {
        let guess = norm2(sub(p, closest(&self.faces[*seat as usize].0, p)));
        let reach = guess * (1. + 1e-6) + 1e-12;
        let mut best = (f64::MAX, 0., [0.; 3], [0.; 3]);
        let mut limit = reach;
        let mut stack = [(0u32, 0f64); 40];
        let mut top = 0;
        let mut code = self.root;
        loop {
            if code & FACE != 0 {
                let k = code & !FACE;
                let (t, normal) = &self.faces[k as usize];
                let v = sub(p, closest(t, p));
                let d = norm2(v);
                let eps = best.0 * 1e-9 + 1e-14;
                let side = dot(v, *normal);
                // Faces around a shared corner tie. The one seen most
                // squarely decides the side.
                if d < best.0 - eps || (d <= best.0 + eps && side.abs() > f64::abs(best.1)) {
                    best = (d.min(best.0), side, v, *normal);
                    *seat = k;
                    limit = reach.min(best.0 * (1. + 1e-9) + 1e-14);
                }
            } else {
                let n = &self.nodes[code as usize];
                let mut d = [0f64; 2];
                for k in 0..3 {
                    for side in 0..2 {
                        let e = (n.lo[k][side] - p[k]).max(p[k] - n.hi[k][side]).max(0.);
                        d[side] += e * e;
                    }
                }
                let near = usize::from(d[1] < d[0]);
                if d[1 - near] <= limit {
                    stack[top] = (n.child[1 - near], d[1 - near]);
                    top += 1;
                }
                if d[near] <= limit {
                    code = n.child[near];
                    continue;
                }
            }
            loop {
                if top == 0 {
                    let d = best.0.sqrt();
                    let s = if best.1 < 0. { -1. } else { 1. };
                    let g = if d > 1e-6 {
                        scale(best.2, s / d)
                    } else {
                        best.3
                    };
                    return (s * d, g);
                }
                top -= 1;
                if stack[top].1 <= limit {
                    code = stack[top].0;
                    break;
                }
            }
        }
    }
}
/// A sharp edge of a source solid that survives on the joined shape.
struct Edge {
    points: Vec<Point>,
}
impl Edge {
    fn nearest(&self, p: Point) -> (f64, Point) {
        let mut best = (f64::INFINITY, p);
        for w in self.points.windows(2) {
            let e = sub(w[1], w[0]);
            let t = (dot(sub(p, w[0]), e) / norm2(e).max(1e-18)).clamp(0., 1.);
            let q = mix(w[0], w[1], t);
            let d = norm2(sub(p, q));
            if d < best.0 {
                best = (d, q)
            }
        }
        (best.0.sqrt(), best.1)
    }
}
fn edges(shape: &Shape, parts: &[(Mesh, bool, f64)]) -> Vec<(Edge, Vec<[Point; 2]>)> {
    let mut out = vec![];
    for (mesh, _, _) in parts {
        let normal = |f: &[u32; 3]| {
            let [a, b, c] = f.map(|i| mesh.vertices[i as usize]);
            unit(cross(sub(b, a), sub(c, a)))
        };
        let mut half: HashMap<(u32, u32), Point> = HashMap::new();
        let mut near: BTreeMap<u32, Vec<(u32, [Point; 2])>> = BTreeMap::new();
        for f in &mesh.faces {
            let n = normal(f);
            for i in 0..3 {
                let (a, b) = (f[i], f[(i + 1) % 3]);
                if let Some(&m) = half.get(&(b, a)) {
                    if dot(m, n) < 0.88 {
                        near.entry(a).or_default().push((b, [m, n]));
                        near.entry(b).or_default().push((a, [m, n]));
                    }
                }
                half.insert((a, b), n);
            }
        }
        let limit = shape.0.iter().map(|p| p.2).fold(0., f64::max) / 4. + 0.01;
        let mut seen = HashSet::new();
        // Open ends first, closed loops afterwards.
        let mut starts: Vec<_> = near.keys().copied().collect();
        starts.sort_by_key(|v| near[v].len() == 2);
        for v in starts {
            for (w, sides) in near[&v].clone() {
                if !seen.insert(key(v, w)) {
                    continue;
                }
                let (mut a, mut b) = (v, w);
                let mut chain = vec![(a, sides), (b, sides)];
                while near[&b].len() == 2 {
                    let Some(&(c, s)) = near[&b].iter().find(|c| c.0 != a) else {
                        break;
                    };
                    if !seen.insert(key(b, c)) {
                        break;
                    }
                    (a, b) = (b, c);
                    chain.push((c, s));
                }
                let mut run: (Vec<Point>, Vec<[Point; 2]>) = (vec![], vec![]);
                for (i, s) in chain.into_iter().map(Some).chain([None]).map(|c| match c {
                    Some((i, s)) => (Some(mesh.vertices[i as usize]), s),
                    None => (None, [[0.; 3]; 2]),
                }) {
                    let keep = i.filter(|&p| shape.at(p).0.abs() < limit).and_then(|p| {
                        // Still an edge once the shapes are joined?
                        let q = shape.project(p);
                        let [m, n] = s;
                        let step = |a: Point, b: Point| unit(sub(scale(a, dot(a, b)), b));
                        let [x, y] = [step(m, n), step(n, m)]
                            .map(|d| unit(shape.at(shape.project(add(q, scale(d, 0.8)))).1));
                        (dot(x, y) < 0.88).then_some(q)
                    });
                    if let Some(p) = keep {
                        run.0.push(p);
                        run.1.push(s);
                    } else {
                        let (points, normals) = std::mem::take(&mut run);
                        if points.len() > 2 {
                            out.push((Edge { points }, normals));
                        }
                    }
                }
            }
        }
    }
    out
}
// Value and slope of the distance at one point.
#[derive(Clone, Copy, Default)]
struct Plane {
    at: Point,
    f: f64,
    g: Point,
}
impl Plane {
    fn drop(&self, p: Point) -> Point {
        let f = self.f + dot(self.g, sub(p, self.at));
        sub(p, scale(self.g, f / norm2(self.g).max(0.2)))
    }
}
// Nearest face per part, reused between close queries.
const SEATS: usize = 16;
type Seats = [u32; SEATS];
pub(super) struct Shape(Vec<(Soup, bool, f64)>);
impl Shape {
    pub(super) fn new(parts: &[(Mesh, bool, f64)]) -> Self {
        Self(
            parts
                .iter()
                .map(|(m, c, w)| (Soup::new(m), *c, *w))
                .collect(),
        )
    }
    // The same formula as the sampled grid, without a grid.
    fn at(&self, p: Point) -> (f64, Point) {
        self.near(p, &mut [0; SEATS])
    }
    fn near(&self, p: Point, seats: &mut Seats) -> (f64, Point) {
        let mut f = f64::INFINITY;
        let mut g = [0.; 3];
        for (k, (soup, cut, w)) in self.0.iter().enumerate() {
            let gap = soup.gap(p);
            if (*cut && -gap <= f && gap > 0.) || (!*cut && gap >= f + w) {
                continue;
            }
            let (v, dv) = soup.signed(p, &mut seats[k % SEATS]);
            if *cut {
                if -v > f {
                    (f, g) = (-v, scale(dv, -1.));
                }
                continue;
            }
            let gap = (f - v).abs();
            let low = if v < f { dv } else { g };
            if gap < *w {
                let s = (w - gap) / (2. * w) * (f - v).signum();
                g = add(low, scale(sub(g, dv), s));
                f = f.min(v) - (w - gap).powi(2) / (4. * w);
            } else {
                g = low;
                f = f.min(v);
            }
        }
        (f, g)
    }
    fn project(&self, p: Point) -> Point {
        self.pull(p, 8, 1e-6)
    }
    fn pull(&self, p: Point, steps: usize, near: f64) -> Point {
        let last = self.touch(p, steps, near);
        last.drop(last.at)
    }
    // The tangent plane reached by walking from p to the surface.
    fn touch(&self, p: Point, steps: usize, near: f64) -> Plane {
        let mut seats = [0; SEATS];
        let mut last = Plane::default();
        let mut at = p;
        for _ in 0..steps {
            let (f, g) = self.near(at, &mut seats);
            last = Plane { at, f, g };
            if f.abs() < near {
                break;
            }
            at = last.drop(at);
        }
        last
    }
}

// ---- Block copy ----
#[derive(Clone)]
struct Blocks {
    n: [usize; 3],
    full: Vec<bool>,
    f: Vec<f64>,
    origin: Point,
    h: f64,
}
type Facet = (usize, bool, Vec<usize>);
// Number of faces that meet at a lattice corner, or None if pinched.
fn corner(mask: u8) -> Option<u8> {
    let on = |i: usize| mask >> i & 1 == 1;
    let mut n = 0;
    let mut seen = [false; 8];
    let mut groups = [0, 0];
    for i in 0..8 {
        for a in 0..3 {
            n += u8::from(i & (1 << a) == 0 && on(i) != on(i | 1 << a));
        }
        if !seen[i] {
            groups[usize::from(on(i))] += 1;
            let mut stack = vec![i];
            while let Some(j) = stack.pop() {
                if !std::mem::replace(&mut seen[j], true) {
                    stack.extend((0..3).map(|a| j ^ 1 << a).filter(|&k| on(k) == on(i)))
                }
            }
        }
    }
    (groups[0] <= 1 && groups[1] <= 1).then_some(n)
}
impl Blocks {
    fn stride(&self) -> [usize; 3] {
        [1, self.n[0], self.n[0] * self.n[1]]
    }
    fn cell(&self, i: usize) -> [usize; 3] {
        [
            i % self.n[0],
            i / self.n[0] % self.n[1],
            i / self.n[0] / self.n[1],
        ]
    }
    // Irregular corners and four times the Euler number inside a box.
    fn cost(&self, table: &[Option<u8>], lo: [usize; 3], hi: [usize; 3]) -> Option<(i32, i32)> {
        let s = self.stride();
        let (mut odd, mut euler) = (0, 0);
        for z in lo[2]..=hi[2] {
            for y in lo[1]..=hi[1] {
                for x in lo[0]..=hi[0] {
                    let i = x + y * s[1] + z * s[2];
                    let mut m = 0;
                    for k in 0..8 {
                        let j = i + (k & 1) + (k >> 1 & 1) * s[1] + (k >> 2) * s[2];
                        m |= u8::from(self.full[j]) << k;
                    }
                    if m == 0 || m == 255 {
                        continue;
                    }
                    let v = i32::from(table[m as usize]?);
                    odd += (v - 4).abs();
                    euler += 4 - v;
                }
            }
        }
        Some((odd, euler))
    }
    // Fill or clear the least certain block at every pinched corner.
    fn repair(&mut self, table: &[Option<u8>]) -> Vec<bool> {
        let s = self.stride();
        for _ in 0..12 {
            let mut fixed = true;
            for i in 0..self.full.len() - s[2] - s[1] - 1 {
                let ids: [usize; 8] =
                    std::array::from_fn(|k| i + (k & 1) + (k >> 1 & 1) * s[1] + (k >> 2) * s[2]);
                let mask = |b: &Self| (0..8).fold(0u8, |m, k| m | u8::from(b.full[ids[k]]) << k);
                if table[mask(self) as usize].is_some() {
                    continue;
                }
                fixed = false;
                let mut order = ids;
                order.sort_unstable_by(|&a, &b| self.f[a].abs().total_cmp(&self.f[b].abs()));
                for j in order {
                    self.full[j] ^= true;
                    if table[mask(self) as usize].is_some() {
                        break;
                    }
                    self.full[j] ^= true;
                }
            }
            if fixed {
                break;
            }
        }
        self.full.clone()
    }
    fn whole(&self, table: &[Option<u8>]) -> Option<(i32, i32)> {
        self.cost(table, [0; 3], self.n.map(|n| n - 2))
    }
    fn facets(&self) -> Vec<Facet> {
        let s = self.stride();
        let mut out = vec![];
        for axis in 0..3 {
            for up in [false, true] {
                let open = |i: usize| {
                    self.full[i] && !self.full[if up { i + s[axis] } else { i - s[axis] }]
                };
                let mut seen = HashSet::new();
                for (i, &full) in self.full.iter().enumerate() {
                    if !full || !open(i) || !seen.insert(i) {
                        continue;
                    }
                    let mut cells = vec![i];
                    let mut k = 0;
                    while k < cells.len() {
                        for a in (0..3).filter(|&a| a != axis) {
                            for j in [cells[k] - s[a], cells[k] + s[a]] {
                                if open(j) && seen.insert(j) {
                                    cells.push(j)
                                }
                            }
                        }
                        k += 1;
                    }
                    out.push((axis, up, cells));
                }
            }
        }
        out
    }
    // Slide whole flat facets while that removes irregular corners and
    // leaves the topology alone.
    fn simplify(&mut self, table: &[Option<u8>], grow: f64, shrink: f64) {
        let s = self.stride();
        for _ in 0..400 {
            let mut best: Option<(f64, bool, Vec<usize>)> = None;
            for (axis, up, cells) in self.facets() {
                for fill in [true, false] {
                    'depth: for d in 1..=4 {
                        let mut change = vec![];
                        for &c in &cells {
                            for k in 0..d {
                                let k = if fill { k as isize + 1 } else { -(k as isize) };
                                let k = if up { k } else { -k } * s[axis] as isize;
                                let j = c.wrapping_add_signed(k);
                                let q = self.cell(j);
                                if j >= self.full.len()
                                    || (0..3).any(|a| q[a] < 2 || q[a] + 3 > self.n[a])
                                    || (fill && self.f[j] > grow * self.h)
                                    || (!fill && self.f[j] < -shrink * self.h)
                                {
                                    break 'depth;
                                }
                                if self.full[j] != fill {
                                    change.push(j)
                                }
                            }
                        }
                        if change.is_empty() {
                            continue;
                        }
                        let mut lo = [usize::MAX; 3];
                        let mut hi = [0; 3];
                        for &j in &change {
                            let q = self.cell(j);
                            for a in 0..3 {
                                lo[a] = lo[a].min(q[a] - 1);
                                hi[a] = hi[a].max(q[a]);
                            }
                        }
                        let old = self.cost(table, lo, hi);
                        change.iter().for_each(|&j| self.full[j] = fill);
                        let new = self.cost(table, lo, hi);
                        change.iter().for_each(|&j| self.full[j] = !fill);
                        if let (Some(a), Some(b)) = (old, new) {
                            let gain = f64::from(a.0 - b.0) / (change.len() as f64).sqrt();
                            if a.1 == b.1 && gain > 0. && best.as_ref().is_none_or(|b| gain > b.0) {
                                best = Some((gain, fill, change));
                            }
                        }
                    }
                }
            }
            let Some((_, fill, change)) = best else {
                break;
            };
            change.iter().for_each(|&j| self.full[j] = fill);
        }
    }
    fn connected(&self) -> bool {
        let s = self.stride();
        [true, false].into_iter().all(|kind| {
            let mut seen = vec![false; self.full.len()];
            let Some(first) = self.full.iter().position(|&f| f == kind) else {
                return false;
            };
            let mut stack = vec![first];
            while let Some(i) = stack.pop() {
                if std::mem::replace(&mut seen[i], true) {
                    continue;
                }
                let q = self.cell(i);
                for a in 0..3 {
                    if q[a] > 0 && self.full[i - s[a]] == kind {
                        stack.push(i - s[a])
                    }
                    if q[a] + 1 < self.n[a] && self.full[i + s[a]] == kind {
                        stack.push(i + s[a])
                    }
                }
            }
            seen.iter().zip(&self.full).all(|(&s, &f)| s || f != kind)
        })
    }
}

// ---- Faces on the shape ----
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Patch {
    pub n: [usize; 2],
    pub ids: Vec<u32>,
    pub facet: usize,
    pub poles: Vec<Point>, // (n[0]+3) by (n[1]+3), first direction runs fastest
}
impl Patch {
    pub(crate) fn id(&self, i: usize, j: usize) -> u32 {
        self.ids[j * (self.n[0] + 1) + i]
    }
    pub(crate) fn sides(&self) -> [Vec<u32>; 4] {
        let [n, m] = self.n;
        [
            (0..=n).map(|i| self.id(i, 0)).collect(),
            (0..=m).map(|j| self.id(n, j)).collect(),
            (0..=n).rev().map(|i| self.id(i, m)).collect(),
            (0..=m).rev().map(|j| self.id(0, j)).collect(),
        ]
    }
    fn at(&self, u: f64, v: f64) -> Point {
        let (i, a) = basis(self.n[0], u);
        let (j, b) = basis(self.n[1], v);
        let mut p = [0.; 3];
        for (y, b) in b.into_iter().enumerate() {
            for (x, a) in a.into_iter().enumerate() {
                p = add(
                    p,
                    scale(self.poles[(j + y) * (self.n[0] + 3) + i + x], a * b),
                );
            }
        }
        p
    }
}
fn basis(n: usize, u: f64) -> (usize, [f64; 4]) {
    let i = (u.floor() as usize).min(n - 1);
    let knot = |k: usize| (k as f64 - 3.).clamp(0., n as f64);
    let k = i + 3;
    let mut b = [1., 0., 0., 0.];
    for d in 1..4 {
        let mut saved = 0.;
        for (r, b) in b[..d].iter_mut().enumerate() {
            let (hi, lo) = (knot(k + r + 1), knot(k + 1 + r - d));
            let t = *b / (hi - lo);
            *b = saved + (hi - u) * t;
            saved = (u - lo) * t;
        }
        b[d] = saved;
    }
    (i, b)
}
/// Twice continuously differentiable cubic through points at whole
/// parameters. Returns the slope at each point.
fn slopes(p: &[Point], first: Point, last: Point) -> Vec<Point> {
    let n = p.len() - 1;
    let mut d = vec![first; n + 1];
    d[n] = last;
    let mut c = vec![0.; n + 1];
    for i in 1..n {
        let r = scale(sub(p[i + 1], p[i - 1]), 3.);
        let w = 1. / (4. - c[i - 1]);
        c[i] = w;
        d[i] = scale(sub(r, d[i - 1]), w);
    }
    for i in (1..n).rev() {
        d[i] = sub(d[i], scale(d[i + 1], c[i]));
    }
    d
}
pub(crate) fn poles(p: &[Point], first: Point, last: Point) -> Vec<Point> {
    let n = p.len() - 1;
    let d = slopes(p, first, last);
    let mut out = vec![p[0], add(p[0], scale(d[0], 1. / 3.))];
    for i in 1..n {
        let a = add(p[i], scale(d[i], 1. / 3.));
        let b = sub(p[i + 1], scale(d[i + 1], 1. / 3.));
        out.push(sub(scale(a, 2.), b));
    }
    out.extend([sub(p[n], scale(d[n], 1. / 3.)), p[n]]);
    out
}

/// One face over a whole block side, trimmed by the sharp edges around it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Cap {
    pub face: Patch,
    pub loops: Vec<Vec<u32>>,
    // Start and directions of the face parameters, in cells.
    from: Point,
    axes: [Point; 2],
}
impl Cap {
    fn below(&self, p: Point) -> Point {
        let [u, v] = self.axes.map(|a| dot(sub(p, self.from), a));
        self.face.at(u, v)
    }
}
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Skin {
    pub caps: Vec<Cap>,
    pub points: Vec<Point>,
    pub patches: Vec<Patch>,
    /// Shared boundary curves. Vertex ids along the curve and its poles.
    pub edges: Vec<(Vec<u32>, Vec<Point>)>,
    pub error: [f64; 2],
}
// How strongly cells crowd into tight bends.
const CROWD: f64 = 4.;
// Most rounds of evening out what is left over.
const BALANCE: usize = 6;
// Most points on one joined shape.
const MOST: usize = 120_000;
#[derive(Clone, Copy, PartialEq)]
enum Pass {
    Loose, // drift toward the shape
    Rough, // stay close to it
    Crowd, // the same, with smaller cells in tight bends
    Exact, // stay on it, measuring at every step
}
// Points moved along the normals of the shape, and how far each should sit from it.
#[derive(Clone)]
struct Level {
    start: Vec<Point>,
    off: Vec<f64>,
    normal: Vec<Point>,
    shift: Vec<f64>,
    goal: Vec<f64>,
    room: Vec<f64>,
}
struct Net<'a> {
    shape: &'a Shape,
    sharp: &'a [(Edge, Vec<[Point; 2]>)],
    /// Which sharp edge a point slides on.
    tie: Vec<Option<usize>>,
    p: Vec<Point>,
    patches: Vec<Patch>,
    ridge: HashSet<(u32, u32)>,
    ring: Vec<Vec<u32>>,
    hard: Vec<bool>,
}
fn key(a: u32, b: u32) -> (u32, u32) {
    (a.min(b), a.max(b))
}
impl Net<'_> {
    fn quads(&self) -> Vec<[u32; 4]> {
        let mut q = vec![];
        for p in &self.patches {
            for j in 0..p.n[1] {
                for i in 0..p.n[0] {
                    q.push([
                        p.id(i, j),
                        p.id(i + 1, j),
                        p.id(i + 1, j + 1),
                        p.id(i, j + 1),
                    ]);
                }
            }
        }
        q
    }
    fn link(&mut self) {
        let mut next = vec![vec![]; self.p.len()];
        for q in self.quads() {
            for i in 0..4 {
                next[q[i] as usize].push((q[(i + 1) % 4], q[(i + 3) % 4]))
            }
        }
        self.ring = next
            .into_iter()
            .map(|fan| {
                let mut r = vec![fan[0].0];
                while r.len() < fan.len() {
                    let last = *r.last().unwrap();
                    r.push(fan.iter().find(|f| f.0 == last).unwrap().1);
                }
                r
            })
            .collect();
        self.hard = vec![false; self.p.len()];
        self.tie.resize(self.p.len(), None);
    }
    fn refine(&mut self) {
        let mut mids = HashMap::new();
        let mut ridge = HashSet::new();
        for patch in &mut self.patches {
            let [n, m] = patch.n;
            let mut ids = vec![0; (2 * n + 1) * (2 * m + 1)];
            let old = |i: usize, j: usize| patch.ids[j * (n + 1) + i];
            let pts = &mut self.p;
            for j in 0..=2 * m {
                for i in 0..=2 * n {
                    let c = [
                        old(i / 2, j / 2),
                        old(i.div_ceil(2), j / 2),
                        old(i / 2, j.div_ceil(2)),
                        old(i.div_ceil(2), j.div_ceil(2)),
                    ];
                    ids[j * (2 * n + 1) + i] = match (i % 2, j % 2) {
                        (0, 0) => c[0],
                        (1, 1) => {
                            let s = c.iter().fold([0.; 3], |s, &k| add(s, pts[k as usize]));
                            pts.push(scale(s, 0.25));
                            pts.len() as u32 - 1
                        }
                        _ => {
                            let e = key(c[0], c[3]);
                            *mids.entry(e).or_insert_with(|| {
                                pts.push(mix(pts[e.0 as usize], pts[e.1 as usize], 0.5));
                                pts.len() as u32 - 1
                            })
                        }
                    };
                }
            }
            patch.n = [2 * n, 2 * m];
            patch.ids = ids;
        }
        for &(a, b) in &self.ridge {
            let m = mids[&(a, b)];
            ridge.extend([key(a, m), key(b, m)]);
        }
        let ties: Vec<_> = self
            .ridge
            .iter()
            .filter(|e| self.tie[e.0 as usize].is_some())
            .filter(|e| self.tie[e.0 as usize] == self.tie[e.1 as usize])
            .map(|e| (mids[e], self.tie[e.0 as usize]))
            .collect();
        self.ridge = ridge;
        self.link();
        for (m, t) in ties {
            self.tie[m as usize] = t
        }
    }
    // Slide every point toward the middle of its neighbours and back
    // onto the shape. Tied points slide along their sharp edge.
    // Even out the net and pull it onto the shape. Measuring the shape is slow,
    // so rough passes reuse the last tangent plane between every third step.
    fn relax(&mut self, steps: usize, pass: Pass) {
        let pull: f64 = if pass == Pass::Loose { 0.25 } else { 1. };
        let (newton, close) = match pass {
            Pass::Exact => (8, 1e-4),
            _ => (1, 1e-3),
        };
        let mut near: Vec<bool> = self.tie.iter().map(|t| t.is_some()).collect();
        for _ in 0..4 {
            let old = near.clone();
            for (v, ring) in self.ring.iter().enumerate() {
                near[v] |= ring.iter().any(|&a| old[a as usize]);
            }
        }
        let mut plane: Vec<Plane> = vec![];
        for step in 0..steps {
            let reuse = pass != Pass::Exact && step % 3 > 0 && step + 1 < steps;
            let old = &self.p;
            let next = spread(old.len(), |v| {
                let mean = |ids: &mut dyn Iterator<Item = &u32>| {
                    let (s, n) = ids.fold(([0.; 3], 0.), |(s, n), &i| {
                        (add(s, old[i as usize]), n + 1.)
                    });
                    scale(s, 1. / n)
                };
                if let Some(t) = self.tie[v] {
                    let same: Vec<_> = self
                        .beside(v as u32)
                        .filter(|&a| self.tie[a as usize] == Some(t))
                        .collect();
                    let goal = match same.len() {
                        2 => mean(&mut same.iter()),
                        _ => old[v],
                    };
                    let to = self.sharp[t].0.nearest(mix(old[v], goal, 0.6)).1;
                    return (mix(old[v], to, pull.max(0.5)), Plane::default());
                }
                // Neighbours across a bend pull harder, so tight curves get
                // smaller cells.
                let goal = if plane.is_empty() || matches!(pass, Pass::Loose | Pass::Rough) {
                    mean(&mut self.ring[v].iter())
                } else {
                    let (mut sum, mut all) = ([0.; 3], 0.);
                    for &a in &self.ring[v] {
                        let turn = match self.tie[a as usize] {
                            Some(_) => 0.,
                            None => norm2(sub(unit(plane[v].g), unit(plane[a as usize].g))).sqrt(),
                        };
                        let w = 1. + CROWD * turn;
                        sum = add(sum, scale(old[a as usize], w));
                        all += w;
                    }
                    scale(sum, 1. / all)
                };
                let q = mix(old[v], goal, 0.6);
                let last = if reuse {
                    plane[v]
                } else {
                    self.shape.touch(q, newton, close)
                };
                let to = mix(q, last.drop(q), pull);
                // Stay on this side of a sharp edge.
                if near[v] && pull == 1. {
                    let ring = &self.ring[v];
                    let mut n = [0.; 3];
                    for i in 0..ring.len() {
                        let [a, b] = [ring[i], ring[(i + 1) % ring.len()]].map(|i| old[i as usize]);
                        n = add(n, cross(sub(a, old[v]), sub(b, old[v])));
                    }
                    let faces = |g: Point| dot(unit(n), unit(g)) > 0.4;
                    if !faces(last.g) {
                        let back = self.shape.touch(old[v], newton, close);
                        if faces(back.g) {
                            return (back.drop(old[v]), back);
                        }
                    }
                }
                (to, last)
            });
            (self.p, plane) = next.into_iter().unzip();
        }
    }
    fn beside(&self, v: u32) -> impl Iterator<Item = u32> + '_ {
        self.ring[v as usize]
            .iter()
            .copied()
            .filter(move |&a| self.ridge.contains(&key(a, v)))
    }
    // Give each block edge the sharp edge that runs beside it and faces
    // the same two ways.
    fn attach(&mut self, h: f64, faces: &HashMap<(u32, u32), [Point; 2]>) {
        for v in 0..self.p.len() {
            let p = self.p[v];
            let reach = self.shape.at(p).0.abs() + 1.6 * h;
            let mut best = (reach, None);
            for (t, (edge, sides)) in self.sharp.iter().enumerate() {
                let (d, q) = edge.nearest(p);
                if d >= best.0 {
                    continue;
                }
                let k = (0..edge.points.len())
                    .min_by(|&a, &b| {
                        norm2(sub(edge.points[a], q)).total_cmp(&norm2(sub(edge.points[b], q)))
                    })
                    .unwrap();
                let [m, n] = sides[k];
                let fits = self.beside(v as u32).any(|a| {
                    let [f, g] = faces[&key(a, v as u32)];
                    let x = dot(m, f).min(dot(n, g)).max(dot(m, g).min(dot(n, f)));
                    x > 0.4
                });
                if fits {
                    best = (d, Some(t))
                }
            }
            self.tie[v] = best.1;
        }
        for _ in 0..3 {
            let old = self.tie.clone();
            for v in 0..self.p.len() {
                let near: Vec<_> = self.beside(v as u32).map(|a| old[a as usize]).collect();
                if old[v].is_some() && !near.contains(&old[v]) {
                    self.tie[v] = None;
                }
                if old[v].is_none() && near.len() == 2 && near[0].is_some() && near[0] == near[1] {
                    self.tie[v] = near[0];
                }
            }
        }
    }
    // A tied point stays sharp only where the two sides really differ.
    // Where the faces stray too far to one side, aim the points at the other.
    fn balance(&self, level: &mut Level, range: &[[f64; 2]], aim: f64, step: f64) {
        let share = |v: usize| ((range[v][1].max(-range[v][0]) / aim - 0.6) / 0.4).clamp(0., 1.);
        let mut push = spread(self.p.len(), |v| {
            let [low, high] = range[v];
            let off = level.off[v] + level.shift[v];
            step * share(v) * (low.min(off) + high.max(off)) / 2.
        });
        for (v, room) in level.room.iter_mut().enumerate() {
            let near = self.ring[v].iter().map(|&a| share(a as usize));
            *room *= 1. - 0.5 * near.fold(share(v), f64::max);
        }
        // Spread the correction, so it bends the surface gently.
        push = spread(push.len(), |v| {
            let ring = &self.ring[v];
            let sum: f64 = ring.iter().map(|&a| push[a as usize]).sum();
            (push[v] + sum / ring.len() as f64) / 2.
        });
        for (c, p) in level.goal.iter_mut().zip(push) {
            *c = (*c - p).clamp(-aim, aim);
        }
    }
    fn harden(&mut self) {
        let mut around = vec![vec![]; self.p.len()];
        for q in self.quads() {
            for v in q {
                around[v as usize].push(q)
            }
        }
        self.hard = spread(self.p.len(), |v| {
            self.tie[v].is_some() && {
                let n: Vec<_> = around[v]
                    .iter()
                    .map(|q| {
                        let c = scale(
                            q.iter().fold([0.; 3], |s, &i| add(s, self.p[i as usize])),
                            0.25,
                        );
                        unit(self.shape.at(self.shape.project(mix(self.p[v], c, 0.2))).1)
                    })
                    .collect();
                n.iter().any(|a| n.iter().any(|b| dot(*a, *b) < 0.94))
            }
        });
    }
    fn bent(&self, q: [u32; 4]) -> bool {
        let p = q.map(|i| self.p[i as usize]);
        let c = scale(p.iter().fold([0.; 3], |s, &p| add(s, p)), 0.25);
        let g = unit(self.shape.at(self.shape.project(c)).1);
        (0..4).any(|k| {
            let (a, b) = (sub(p[(k + 1) % 4], p[k]), sub(p[(k + 3) % 4], p[k]));
            dot(cross(a, b), g) < 0.08 * (norm2(a) * norm2(b)).sqrt()
        })
    }
    // Block sides with a sharp edge all around that open to one side.
    fn lids(&self) -> Vec<(usize, Vec<Vec<u32>>)> {
        let mut out = vec![];
        let mut sides: BTreeMap<usize, HashSet<(u32, u32)>> = BTreeMap::new();
        for p in &self.patches {
            let open = sides.entry(p.facet).or_default();
            for s in p.sides() {
                for w in s.windows(2) {
                    if !open.remove(&(w[1], w[0])) {
                        open.insert((w[0], w[1]));
                    }
                }
            }
        }
        for (facet, open) in sides {
            if !open.iter().all(|e| self.tie[e.0 as usize].is_some()) {
                continue;
            }
            let mut next: BTreeMap<u32, u32> = open.into_iter().collect();
            let mut loops = vec![];
            while let Some((&a, _)) = next.iter().next() {
                let mut ring = vec![a];
                while let Some(b) = next.remove(ring.last().unwrap()) {
                    ring.push(b)
                }
                loops.push(ring);
            }
            out.push((facet, loops));
        }
        out
    }
    // Smooth height field over the best plane through a block side.
    // Points across a whole cap and its overall direction.
    fn sheet(&self, facet: usize) -> (Vec<Point>, Point) {
        let mut data: Vec<Point> = vec![];
        let mut z = [0.; 3];
        for q in self.patches.iter().filter(|q| q.facet == facet) {
            let edge = |&&i: &&u32| self.tie[i as usize].is_some();
            data.extend(q.ids.iter().filter(edge).map(|&i| self.p[i as usize]));
            for j in 0..q.n[1] {
                for i in 0..q.n[0] {
                    let at = |i, j| self.p[q.id(i, j) as usize];
                    z = add(
                        z,
                        cross(
                            sub(at(i + 1, j + 1), at(i, j)),
                            sub(at(i, j + 1), at(i + 1, j)),
                        ),
                    );
                }
            }
        }
        let z = unit(z);
        for q in self.patches.iter().filter(|q| q.facet == facet) {
            data.extend(
                spread(q.n[0] * q.n[1] * 16, |k| {
                    let (i, j) = (k / 16 % q.n[0], k / 16 / q.n[0]);
                    let [a, b] = [k % 4, k / 4 % 4].map(|k| k as f64 / 4.);
                    let at = |i, j| self.p[q.id(i, j) as usize];
                    let p = mix(
                        mix(at(i, j), at(i + 1, j), a),
                        mix(at(i, j + 1), at(i + 1, j + 1), a),
                        b,
                    );
                    let t = self.shape.project(p);
                    // Leave out points that slid over the edge.
                    let near = norm2(sub(t, p)) < 0.04 && dot(unit(self.shape.at(t).1), z) > 0.3;
                    near.then_some(t)
                })
                .into_iter()
                .flatten(),
            );
        }
        (data, z)
    }
    // One face over a whole cap, fitted to the shape and trimmed by its edges.
    fn lid(
        (data, z): &(Vec<Point>, Point),
        facet: usize,
        loops: Vec<Vec<u32>>,
        tolerance: f64,
    ) -> Result<Cap> {
        let z = *z;
        let x = unit(cross(
            if z[0].abs() < 0.8 {
                [1., 0., 0.]
            } else {
                [0., 1., 0.]
            },
            z,
        ));
        let y = cross(z, x);
        let o = data[0];
        let flat: Vec<Point> = data
            .iter()
            .map(|&p| [dot(sub(p, o), x), dot(sub(p, o), y), dot(sub(p, o), z)])
            .collect();
        let range = |k: usize| {
            let lo = flat.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min);
            let hi = flat.iter().map(|p| p[k]).fold(f64::NEG_INFINITY, f64::max);
            let m = (hi - lo) * 0.02;
            (lo - m, (hi - lo + 2. * m))
        };
        let (rx, ry) = (range(0), range(1));
        let tall = flat.iter().map(|p| p[2].abs()).fold(0., f64::max);
        if tall > 0.5 * rx.1.max(ry.1) {
            return Err("steep trimmed face".into());
        }
        let mut last = 0.;
        for n in [24, 48, 96] {
            let w = n + 3;
            let rows: Vec<(usize, [f64; 16], f64)> = flat
                .iter()
                .map(|p| {
                    let (i, a) = basis(n, (p[0] - rx.0) / rx.1 * n as f64);
                    let (j, b) = basis(n, (p[1] - ry.0) / ry.1 * n as f64);
                    (
                        j * w + i,
                        std::array::from_fn(|k| a[k % 4] * b[k / 4]),
                        p[2],
                    )
                })
                .collect();
            // Conjugate gradients on the normal equations, with just enough
            // stiffness to define the poles beyond the trimmed edge.
            let stiff = 1e-5 * rows.len() as f64 / (w * w) as f64;
            // Every pole meets at most 7 by 7 others, counted from (-3, -3).
            let mut table = vec![[0f64; 49]; w * w];
            for (at, b, _) in &rows {
                for k in 0..16 {
                    let row = &mut table[at + k / 4 * w + k % 4];
                    for l in 0..16 {
                        row[(l / 4 + 3 - k / 4) * 7 + l % 4 + 3 - k % 4] += b[k] * b[l];
                    }
                }
            }
            for j in 0..w {
                for i in 0..w {
                    for (s, side, inside) in
                        [(1, 1, i > 0 && i + 1 < w), (w, 7, j > 0 && j + 1 < w)]
                    {
                        if inside {
                            let k = j * w + i;
                            let bend = [(k - s, 0, 1.), (k, 1, -2.), (k + s, 2, 1.)];
                            for (a, m, u) in bend {
                                for (_, n, v) in bend {
                                    table[a][24 + n * side - m * side] += stiff * u * v;
                                }
                            }
                        }
                    }
                }
            }
            let apply = |c: &[f64]| -> Vec<f64> {
                (0..w * w)
                    .map(|k| {
                        let (i, j) = (k % w, k / w);
                        let mut sum = 0.;
                        for y in 3usize.saturating_sub(j)..7.min(w + 3 - j) {
                            for x in 3usize.saturating_sub(i)..7.min(w + 3 - i) {
                                sum += table[k][y * 7 + x] * c[(j + y - 3) * w + i + x - 3];
                            }
                        }
                        sum
                    })
                    .collect()
            };
            let mut r = vec![0.; w * w];
            for (at, b, h) in &rows {
                (0..16).for_each(|k| r[at + k / 4 * w + k % 4] += b[k] * h);
            }
            let mut c = vec![0.; w * w];
            let ease =
                |r: &[f64]| -> Vec<f64> { (0..w * w).map(|k| r[k] / table[k][24]).collect() };
            let mut d = ease(&r);
            let mut rr: f64 = r.iter().zip(&d).map(|(x, y)| x * y).sum();
            let stop = rr * 1e-12;
            for _ in 0..1500 {
                if rr <= stop {
                    break;
                }
                let a = apply(&d);
                let t = rr / d.iter().zip(&a).map(|(x, y)| x * y).sum::<f64>();
                for k in 0..w * w {
                    c[k] += t * d[k];
                    r[k] -= t * a[k];
                }
                let e = ease(&r);
                let next: f64 = r.iter().zip(&e).map(|(x, y)| x * y).sum();
                for k in 0..w * w {
                    d[k] = e[k] + next / rr * d[k];
                }
                rr = next;
            }
            let knot = |k: usize| (k as f64 - 3.).clamp(0., n as f64);
            let mean = |k: usize| (knot(k + 1) + knot(k + 2) + knot(k + 3)) / 3. / n as f64;
            let poles = (0..w * w)
                .map(|k| {
                    let (u, v) = (rx.0 + rx.1 * mean(k % w), ry.0 + ry.1 * mean(k / w));
                    add(o, add(add(scale(x, u), scale(y, v)), scale(z, c[k])))
                })
                .collect();
            let face = Patch {
                n: [n, n],
                ids: vec![],
                facet,
                poles,
            };
            // How far the face runs from the points it should pass through.
            let off = flat
                .iter()
                .map(|p| {
                    let q = face.at(
                        (p[0] - rx.0) / rx.1 * n as f64,
                        (p[1] - ry.0) / ry.1 * n as f64,
                    );
                    dot(sub(q, o), z) - p[2]
                })
                .fold(0., |m: f64, d| m.max(d.abs()));
            if off < tolerance * if n < 96 { 0.1 } else { 0.5 } {
                return Ok(Cap {
                    face,
                    loops,
                    from: add(o, add(scale(x, rx.0), scale(y, ry.0))),
                    axes: [scale(x, n as f64 / rx.1), scale(y, n as f64 / ry.1)],
                });
            }
            last = off;
        }
        Err(format!("trimmed face misses by {last:.4} mm"))
    }
    // Halve the grid without aliasing. The filter keeps cubic shapes and
    // removes only ripples that the coarser grid cannot carry.
    fn condense(&self, coarse: &mut Net) {
        let count = coarse.p.len();
        let smooth = |at: &(dyn Fn(u32) -> Point + Sync), v: u32, pair: usize| {
            let ring = &self.ring[v as usize];
            let c = at(v);
            if ring.len() != 4 {
                return c;
            }
            let walk = |a: u32| {
                let a2 = self.across(a, v)?;
                self.across(a2, a)
            };
            let (a, b) = (ring[pair], ring[pair + 2]);
            if self.across(v, a).is_none() {
                return c;
            }
            // Past an edge or an irregular corner, mirror the known side.
            let (a3, b3) = match (walk(a), walk(b)) {
                (Some(a3), Some(b3)) => (at(a3), at(b3)),
                (Some(a3), None) => (at(a3), sub(scale(c, 2.), at(a3))),
                (None, Some(b3)) => (sub(scale(c, 2.), at(b3)), at(b3)),
                _ => return c,
            };
            let near = scale(add(at(a), at(b)), 9. / 32.);
            sub(add(scale(c, 0.5), near), scale(add(a3, b3), 1. / 32.))
        };
        let first = spread(self.p.len(), |v| {
            let at = |i: u32| self.p[i as usize];
            // Average both orders so neither grid direction leads.
            [smooth(&at, v as u32, 0), smooth(&at, v as u32, 1)]
        });
        for v in 0..count {
            if self.tie[v].is_some() || self.ring[v].len() != 4 {
                continue;
            }
            let c = self.p[v];
            coarse.p[v] = sub(add(first[v][0], first[v][1]), c);
        }
    }
    // Cells that cut through the shape, bridge a gap or are overstretched.
    fn stray(&self) -> usize {
        let quads = self.quads();
        let cells = spread(quads.len(), |i| {
            let q = quads[i].map(|v| self.p[v as usize]);
            let c = scale(add(add(q[0], q[1]), add(q[2], q[3])), 0.25);
            let long = (0..4)
                .map(|k| norm2(sub(q[k], q[(k + 1) % 4])).sqrt())
                .fold(0., f64::max);
            (long, self.shape.at(c).0.abs())
        });
        let mut size: Vec<f64> = cells.iter().map(|c| c.0).collect();
        size.sort_by(f64::total_cmp);
        let usual = size[size.len() / 2];
        cells
            .iter()
            .filter(|(long, off)| *long > 8. * usual || *off > 0.3 * long.min(2. * usual))
            .count()
    }
    // Relax a fresh layout and refine it once. Faults only grow from there.
    fn screen(&mut self) -> bool {
        self.relax(30, Pass::Loose);
        self.relax(50, Pass::Rough);
        if self.folded() * 12 >= self.p.len() {
            return false;
        }
        self.refine();
        self.relax(30, Pass::Rough);
        self.sound()
    }
    fn settle(&mut self) -> bool {
        self.relax(30, Pass::Crowd);
        self.refine();
        self.relax(20, Pass::Crowd);
        self.relax(3, Pass::Exact);
        self.sound()
    }
    fn sound(&self) -> bool {
        self.folded() + self.stray() == 0 && !self.sliver()
    }
    // A whole cap squeezed against its own edge. The fold check skips caps.
    fn sliver(&self) -> bool {
        let long = |a: u32, b: u32| norm2(sub(self.p[a as usize], self.p[b as usize])).sqrt();
        let quads = self.quads();
        let mut size: Vec<f64> = quads.iter().map(|q| long(q[0], q[1])).collect();
        size.sort_by(f64::total_cmp);
        let usual = size[size.len() / 2];
        self.lids().into_iter().any(|(facet, loops)| {
            let mut area = [0.; 3];
            for q in self.patches.iter().filter(|q| q.facet == facet) {
                for (i, j) in (0..q.n[0] * q.n[1]).map(|k| (k % q.n[0], k / q.n[0])) {
                    let at = |i, j| self.p[q.id(i, j) as usize];
                    let [u, v] = [
                        sub(at(i + 1, j + 1), at(i, j)),
                        sub(at(i, j + 1), at(i + 1, j)),
                    ];
                    area = add(area, scale(cross(u, v), 0.5));
                }
            }
            let edge = loops.iter().flat_map(|l| l.windows(2));
            let edge: f64 = edge.map(|w| long(w[0], w[1])).sum();
            2. * norm2(area).sqrt() / edge < 0.3 * usual
        })
    }
    fn twin(&self) -> Self {
        Net {
            shape: self.shape,
            p: self.p.clone(),
            patches: self.patches.clone(),
            ridge: self.ridge.clone(),
            ring: self.ring.clone(),
            hard: self.hard.clone(),
            tie: self.tie.clone(),
            sharp: self.sharp,
        }
    }
    fn folded(&self) -> usize {
        // Trimmed faces ignore the grid, so its corners may flatten.
        let lids: HashSet<_> = self.lids().into_iter().map(|l| l.0).collect();
        let mut free = HashSet::new();
        for p in self.patches.iter().filter(|p| lids.contains(&p.facet)) {
            for j in 0..p.n[1] {
                for i in 0..p.n[0] {
                    free.insert([
                        p.id(i, j),
                        p.id(i + 1, j),
                        p.id(i + 1, j + 1),
                        p.id(i, j + 1),
                    ]);
                }
            }
        }
        let quads: Vec<_> = self
            .quads()
            .into_iter()
            .filter(|q| !free.contains(q))
            .collect();
        spread(quads.len(), |i| self.bent(quads[i]))
            .into_iter()
            .filter(|&b| b)
            .count()
    }
    // Even out small kinks. Points move along their normals by at most
    // `room`, and sharp edges stay put.
    fn level(&self, room: f64) -> Level {
        let start = self.p.clone();
        let (off, normal): (Vec<f64>, Vec<Point>) = spread(start.len(), |v| {
            let (f, g) = self.shape.at(start[v]);
            (f / norm2(g).sqrt().max(0.3), unit(g))
        })
        .into_iter()
        .unzip();
        Level {
            shift: vec![0.; start.len()],
            goal: vec![0.; start.len()],
            room: vec![room; start.len()],
            start,
            off,
            normal,
        }
    }
    // Even out the bending. Points stay within their room around the goal.
    fn fair(&mut self, level: &mut Level, steps: usize) {
        let Level {
            start,
            off,
            normal,
            shift,
            goal,
            room,
        } = level;
        let ring = &self.ring;
        let free = |v: usize| self.tie[v].is_none();
        let mean = |of: &[Point], v: usize, all: bool| {
            let (mut sum, mut n) = ([0.; 3], 0.);
            for &a in ring[v].iter().filter(|&&a| all || free(a as usize)) {
                sum = add(sum, of[a as usize]);
                n += 1.;
            }
            scale(sum, 1. / f64::max(n, 1.))
        };
        for _ in 0..steps {
            let p = &self.p;
            let inner = spread(p.len(), |v| match free(v) {
                true => sub(mean(p, v, true), p[v]),
                false => [0.; 3],
            });
            // A sharp edge bends like the points beside it.
            let bend = |v: usize| match free(v) {
                true => inner[v],
                false => mean(&inner, v, false),
            };
            *shift = spread(p.len(), |v| {
                if !free(v) {
                    return 0.;
                }
                let sum = ring[v]
                    .iter()
                    .fold([0.; 3], |s, &a| add(s, bend(a as usize)));
                let push = sub(scale(sum, 1. / ring[v].len() as f64), inner[v]);
                let at = goal[v] - off[v];
                (shift[v] - 0.25 * dot(push, normal[v])).clamp(at - room[v], at + room[v])
            });
            self.p = spread(start.len(), |v| add(start[v], scale(normal[v], shift[v])));
        }
    }
    fn across(&self, v: u32, a: u32) -> Option<u32> {
        let r = &self.ring[v as usize];
        let crease = self.hard[v as usize] && !self.ridge.contains(&key(v, a));
        (r.len() == 4 && !crease).then(|| r[(r.iter().position(|&x| x == a).unwrap() + 2) % 4])
    }
    // Slope leaving v toward a. The far side of a smooth edge sees the
    // same four neighbours and so gets the exact opposite slope.
    fn slope(&self, v: u32, a: u32) -> Point {
        let at = |i: u32| self.p[i as usize];
        let sum = |t: &[(f64, u32)]| t.iter().fold([0.; 3], |s, &(w, i)| add(s, scale(at(i), w)));
        let a2 = self.across(a, v);
        if let Some(b) = self.across(v, a) {
            let b2 = self.across(b, v);
            return match (a2, b2) {
                (Some(a2), Some(b2)) => sum(&[
                    (8. / 12., a),
                    (-8. / 12., b),
                    (-1. / 12., a2),
                    (1. / 12., b2),
                ]),
                (Some(a2), None) => sum(&[(-2. / 6., b), (-3. / 6., v), (1., a), (-1. / 6., a2)]),
                (None, Some(b2)) => sum(&[(2. / 6., a), (3. / 6., v), (-1., b), (1. / 6., b2)]),
                _ => sum(&[(0.5, a), (-0.5, b)]),
            };
        }
        match a2.map(|a2| (a2, self.across(a2, a))) {
            Some((a2, Some(a3))) => sum(&[(-11. / 6., v), (3., a), (-1.5, a2), (1. / 3., a3)]),
            Some((a2, None)) => sum(&[(-1.5, v), (2., a), (-0.5, a2)]),
            None => sub(at(a), at(v)),
        }
    }
    fn trimmed(&self, tolerance: f64) -> Result<Vec<Cap>> {
        let lids = self.lids();
        let sheets: Vec<_> = lids.iter().map(|l| self.sheet(l.0)).collect();
        spread_by(lids.len(), 1, |i| {
            Self::lid(&sheets[i], lids[i].0, lids[i].1.clone(), tolerance)
        })
        .into_iter()
        .collect()
    }
    fn fit(mut self, caps: Vec<Cap>) -> Result<Skin> {
        let mut side = HashSet::new();
        let mut stops = HashSet::new();
        for p in &self.patches {
            for s in p.sides() {
                stops.insert(s[0]);
                side.extend(s.windows(2).map(|w| key(w[0], w[1])));
            }
        }
        // One curve along each unbroken line of face boundaries.
        let mut along: HashMap<(u32, u32), Point> = HashMap::new();
        let mut edges = vec![];
        let mut order: Vec<_> = side.iter().copied().collect();
        order.sort_unstable();
        let on = |v: u32, a: u32| self.across(v, a).filter(|&b| side.contains(&key(v, b)));
        for (a, b) in order {
            if along.contains_key(&(a, b)) {
                continue;
            }
            let (mut v, mut w) = (a, b);
            while let Some(u) = on(v, w) {
                (v, w) = (u, v);
                if v == a && w == b {
                    break;
                }
            }
            let mut line = vec![v, w];
            while let Some(u) = on(w, v) {
                if w == line[0] {
                    break;
                }
                (v, w) = (w, u);
                line.push(w);
            }
            let pts: Vec<_> = line.iter().map(|&i| self.p[i as usize]).collect();
            let n = line.len() - 1;
            let end = scale(self.slope(line[n], line[n - 1]), -1.);
            let d = slopes(&pts, self.slope(line[0], line[1]), end);
            for i in 0..n {
                along.insert((line[i], line[i + 1]), d[i]);
                along.insert((line[i + 1], line[i]), scale(d[i + 1], -1.));
            }
            let mut i = 0;
            for j in 1..=n {
                if stops.contains(&line[j]) || j == n {
                    edges.push((line[i..=j].to_vec(), poles(&pts[i..=j], d[i], d[j])));
                    i = j;
                }
            }
        }
        let slope = |v: u32, a: u32| {
            along
                .get(&(v, a))
                .copied()
                .unwrap_or_else(|| self.slope(v, a))
        };
        let fitted = spread_by(self.patches.len(), 1, |k| {
            let q = &self.patches[k];
            let [n, m] = q.n;
            let at = |i: usize, j: usize| self.p[q.id(i, j) as usize];
            let du = |i: usize, j: usize| {
                if i == 0 {
                    slope(q.id(0, j), q.id(1, j))
                } else {
                    scale(slope(q.id(n, j), q.id(n - 1, j)), -1.)
                }
            };
            let dv = |i: usize, j: usize| {
                if j == 0 {
                    slope(q.id(i, 0), q.id(i, 1))
                } else {
                    scale(slope(q.id(i, m), q.id(i, m - 1)), -1.)
                }
            };
            let lead = |a: Point, b: Point, c: Point| {
                add(scale(a, -1.5), add(scale(b, 2.), scale(c, -0.5)))
            };
            let twist = |i: usize, j: usize| {
                let (s, k) = if i == 0 {
                    (1., [0, 1, 2])
                } else {
                    (-1., [n, n - 1, n - 2])
                };
                let (t, l) = if j == 0 {
                    (1., [0, 1, 2])
                } else {
                    (-1., [m, m - 1, m - 2])
                };
                let a = scale(lead(dv(k[0], j), dv(k[1], j), dv(k[2], j)), s);
                let b = scale(lead(du(i, l[0]), du(i, l[1]), du(i, l[2])), t);
                mix(a, b, 0.5)
            };
            let rows: Vec<_> = (0..=m)
                .map(|j| {
                    let p: Vec<_> = (0..=n).map(|i| at(i, j)).collect();
                    poles(&p, du(0, j), du(n, j))
                })
                .collect();
            let ends = [0, m].map(|j| {
                let p: Vec<_> = (0..=n).map(|i| dv(i, j)).collect();
                poles(&p, twist(0, j), twist(n, j))
            });
            let mut out = vec![[0.; 3]; (n + 3) * (m + 3)];
            for i in 0..n + 3 {
                let col: Vec<_> = rows.iter().map(|r| r[i]).collect();
                for (j, p) in poles(&col, ends[0][i], ends[1][i]).into_iter().enumerate() {
                    out[j * (n + 3) + i] = p;
                }
            }
            out
        });
        for (p, f) in self.patches.iter_mut().zip(fitted) {
            p.poles = f
        }
        Ok(Skin {
            caps,
            points: self.p,
            patches: self.patches,
            edges,
            error: [0.; 2],
        })
    }
}
fn spread<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    spread_by(n, (n / 128).max(32), f)
}
// Share work between cores in pieces of `size`. Results keep their order, and
// work that is already on one of several cores stays there.
fn spread_by<T: Send>(n: usize, size: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    thread_local!(static BUSY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    if n <= size || BUSY.get() {
        return (0..n).map(f).collect();
    }
    let cores = std::thread::available_parallelism().map_or(4, |c| c.get().min(16));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let work = || {
        BUSY.set(true);
        let mut out = vec![];
        loop {
            let a = next.fetch_add(size, std::sync::atomic::Ordering::Relaxed);
            if a >= n {
                return out;
            }
            out.push((a, (a..(a + size).min(n)).map(&f).collect::<Vec<_>>()));
        }
    };
    let mut parts: Vec<_> = std::thread::scope(|s| {
        let jobs: Vec<_> = (0..cores.min(n.div_ceil(size)))
            .map(|_| s.spawn(work))
            .collect();
        jobs.into_iter().flat_map(|j| j.join().unwrap()).collect()
    });
    parts.sort_unstable_by_key(|p| p.0);
    parts.into_iter().flat_map(|p| p.1).collect()
}

fn blocks(shape: &Shape, lo: Point, hi: Point, h: f64) -> Blocks {
    let pad = 5;
    let n: [usize; 3] = std::array::from_fn(|i| ((hi[i] - lo[i]) / h).ceil() as usize + 2 * pad);
    let origin: Point = std::array::from_fn(|i| (lo[i] + hi[i]) / 2. - n[i] as f64 * h / 2.);
    let total = n[0] * n[1] * n[2];
    let f = spread(total, |i| {
        let q = [i % n[0], i / n[0] % n[1], i / n[0] / n[1]];
        shape
            .at(std::array::from_fn(|a| origin[a] + (q[a] as f64 + 0.5) * h))
            .0
    });
    Blocks {
        n,
        full: f.iter().map(|&f| f < 0.).collect(),
        f,
        origin,
        h,
    }
}
fn layout<'a>(shape: &'a Shape, sharp: &'a [(Edge, Vec<[Point; 2]>)], b: &Blocks) -> Net<'a> {
    let mut ids: BTreeMap<[usize; 3], u32> = BTreeMap::new();
    let mut p = vec![];
    let mut patches = vec![];
    let mut ridge = HashSet::new();
    let mut used: HashMap<(u32, u32), (usize, Point)> = HashMap::new();
    let mut faces = HashMap::new();
    for (facet, (axis, up, cells)) in b.facets().into_iter().enumerate() {
        let [bx, cx] = if up {
            [(axis + 1) % 3, (axis + 2) % 3]
        } else {
            [(axis + 2) % 3, (axis + 1) % 3]
        };
        let mut normal = [0.; 3];
        normal[axis] = if up { 1. } else { -1. };
        let level = b.cell(cells[0])[axis] + usize::from(up);
        // Slice both ways and keep the partition with fewer rectangles.
        let cut = |flip: bool| {
            let mut rows: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
            for &c in &cells {
                let q = b.cell(c);
                let (x, y) = if flip { (q[cx], q[bx]) } else { (q[bx], q[cx]) };
                rows.entry(y).or_default().push(x);
            }
            let mut open: BTreeMap<[usize; 2], usize> = BTreeMap::new();
            let mut out = vec![];
            let mut last = 0;
            for (y, mut xs) in rows {
                xs.sort_unstable();
                let mut runs: Vec<[usize; 2]> = vec![];
                for x in xs {
                    match runs.last_mut() {
                        Some([_, e]) if *e == x => *e = x + 1,
                        _ => runs.push([x, x + 1]),
                    }
                }
                open.retain(|r, y0| {
                    let keep = last == y && runs.contains(r);
                    if !keep {
                        out.push((*r, [*y0, last]))
                    }
                    keep
                });
                for r in runs {
                    open.entry(r).or_insert(y);
                }
                last = y + 1;
            }
            out.extend(open.into_iter().map(|(r, y)| (r, [y, last])));
            if flip {
                out.iter_mut().for_each(|r| *r = (r.1, r.0))
            }
            out
        };
        let (a, c) = (cut(false), cut(true));
        for (us, vs) in if a.len() <= c.len() { a } else { c } {
            let n = [us[1] - us[0], vs[1] - vs[0]];
            let mut grid = vec![];
            for v in vs[0]..=vs[1] {
                for u in us[0]..=us[1] {
                    let mut q = [level; 3];
                    q[bx] = u;
                    q[cx] = v;
                    grid.push(*ids.entry(q).or_insert_with(|| {
                        p.push(std::array::from_fn(|i| b.origin[i] + q[i] as f64 * b.h));
                        p.len() as u32 - 1
                    }));
                }
            }
            let patch = Patch {
                n,
                ids: grid,
                facet,
                poles: vec![],
            };
            for s in patch.sides() {
                for w in s.windows(2) {
                    let e = key(w[0], w[1]);
                    if let Some((f, m)) = used.insert(e, (facet, normal)) {
                        if f != facet {
                            ridge.insert(e);
                            faces.insert(e, [m, normal]);
                        }
                    }
                }
            }
            patches.push(patch);
        }
    }
    let mut net = Net {
        shape,
        p,
        patches,
        ridge,
        ring: vec![],
        hard: vec![],
        tie: vec![],
        sharp,
    };
    net.link();
    net.attach(b.h, &faces);
    net
}
/// Lay a net of curved faces over the joined shape. `mesh` is its faceted
/// form and only supplies the extent and the number of holes.
pub(super) fn wrap(
    shape: &Shape,
    parts: &[(Mesh, bool, f64)],
    mesh: &Mesh,
    tolerance: f64,
) -> Result<Skin> {
    let sharp = edges(shape, parts);
    let mut net = search(shape, &sharp, mesh)
        .ok_or("no smooth face layout found. Leave out smooth to keep facets")?;
    // Checks between the points can miss a little, so aim closer.
    let aim = tolerance * 0.8;
    let mut best: Option<Skin> = None;
    for round in 0..4 {
        if round > 0 {
            net.refine();
            net.relax(4, Pass::Exact);
        }
        net.harden();
        if net.p.len() > MOST {
            break;
        }
        let mut copy = net.twin();
        let mut fine = net.twin();
        fine.refine();
        fine.relax(1, Pass::Exact);
        fine.harden();
        fine.condense(&mut copy);
        let mut level = copy.level(aim * 0.6);
        copy.fair(&mut level, 200);
        let caps = copy.trimmed(tolerance)?;
        let mut skin = copy.twin().fit(caps.clone())?;
        let mut range = skin.measure(shape, aim);
        let mut step = 1.5;
        let mut slow = 0;
        let last = net.p.len() * 4 > MOST;
        for _ in 0..BALANCE {
            if skin.error[1] <= tolerance * 0.95 {
                break;
            }
            let mut trial = level.clone();
            copy.balance(&mut trial, &range, aim, step);
            let mut even = copy.twin();
            even.fair(&mut trial, 60);
            let mut next = even.twin().fit(caps.clone())?;
            let found = next.measure(shape, aim);
            // Smaller cells help more once corrections stall.
            slow += usize::from(next.error[1] > 0.96 * skin.error[1]);
            let stall = slow == 2 && !last;
            if next.error[1] < skin.error[1] {
                (copy, level, skin, range) = (even, trial, next, found);
            } else {
                step /= 2.;
            }
            if stall {
                break;
            }
        }
        if net.folded() == 0 && best.as_ref().is_none_or(|b| skin.error[1] < b.error[1]) {
            best = Some(skin)
        }
        if best
            .as_ref()
            .is_some_and(|b| b.error[1] <= tolerance * 0.95)
        {
            break;
        }
    }
    let skin = best.ok_or("smooth faces folded over")?;
    if skin.error[1] > tolerance {
        return Err(format!(
            "smooth faces reach {:.3} mm from the joined shape. Allow at least that much or use facets",
            skin.error[1]
        ));
    }
    Ok(skin)
}
// Try block sizes from coarse to fine. The first sound layout wins.
fn search<'a>(
    shape: &'a Shape,
    sharp: &'a [(Edge, Vec<[Point; 2]>)],
    mesh: &Mesh,
) -> Option<Net<'a>> {
    let table: Vec<_> = (0..=255u8).map(corner).collect();
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for v in &mesh.vertices {
        for k in 0..3 {
            lo[k] = lo[k].min(v[k]);
            hi[k] = hi[k].max(v[k]);
        }
    }
    let euler = 4 * (mesh.vertices.len() as i32 - mesh.faces.len() as i32 / 2);
    let size = sub(hi, lo);
    let mut h = size.into_iter().fold(f64::INFINITY, f64::min) / 2.;
    let mut sizes = vec![];
    while sizes.len() < 14 && size.iter().map(|s| s / h + 10.).product::<f64>() < 400_000. {
        sizes.push(h);
        h *= 0.86;
    }
    // Screen a few sizes side by side, then finish the best that holds up.
    for sizes in sizes.chunks(4) {
        let copies: Vec<_> = sizes
            .iter()
            .flat_map(|&h| {
                let mut b = blocks(shape, lo, hi, h);
                let sound = b.repair(&table);
                let good = b.whole(&table).is_some_and(|s| s.1 == euler) && b.connected();
                let steps: &[_] = match good {
                    true => &[(3.5, 0.9), (1.8, 0.9), (1.0, 0.6)],
                    false => &[],
                };
                let mut copies: Vec<Blocks> = vec![];
                for (grow, shrink) in steps {
                    b.full = sound.clone();
                    b.simplify(&table, *grow, *shrink);
                    if b.connected() && !copies.iter().any(|c| c.full == b.full) {
                        copies.push(b.clone());
                    }
                }
                copies
            })
            .collect();
        let nets = spread_by(copies.len(), 1, |i| {
            let mut net = layout(shape, sharp, &copies[i]);
            net.screen().then_some(net)
        });
        for mut net in nets.into_iter().flatten() {
            if net.settle() {
                return Some(net);
            }
        }
    }
    None
}

impl Skin {
    // Distance from the joined shape, sampled between the net points.
    // Measure between the points, where the faces stray most. Returns the
    // lowest and highest distance around every point.
    fn measure(&mut self, shape: &Shape, aim: f64) -> Vec<[f64; 2]> {
        let mut cells = vec![];
        for q in &self.patches {
            let cap = self.caps.iter().find(|c| c.face.facet == q.facet);
            cells.extend((0..q.n[0] * q.n[1]).map(|k| (q, cap, k % q.n[0], k / q.n[0])));
        }
        let ranges = spread(cells.len(), |k| {
            let (q, cap, i, j) = cells[k];
            let off = |a: usize, b: usize| {
                let p = q.at(i as f64 + a as f64 / 8., j as f64 + b as f64 / 8.);
                let (f, g) = shape.at(cap.map_or(p, |c| c.below(p)));
                f / norm2(g).sqrt().max(0.3)
            };
            let spots = [(4, 0), (0, 4), (4, 4), (2, 2), (6, 2), (2, 6), (6, 6)];
            let (mut low, mut high, mut sum) = (0f64, 0f64, 0.);
            for f in spots.map(|(a, b)| off(a, b)) {
                (low, high, sum) = (low.min(f), high.max(f), sum + f * f / spots.len() as f64);
            }
            // Look closely wherever the limit could be near.
            if high.max(-low) > aim * 0.5 {
                for f in (0..81).map(|k| off(k % 9, k / 9)) {
                    (low, high) = (low.min(f), high.max(f));
                }
            }
            (low, high, sum)
        });
        let mut range = vec![[0f64; 2]; self.points.len()];
        let (mut sum, mut worst) = (0., 0f64);
        for (&(q, cap, i, j), (low, high, part)) in cells.iter().zip(ranges) {
            sum += part;
            worst = worst.max(high).max(-low);
            if cap.is_some() {
                continue;
            }
            for v in [
                q.id(i, j),
                q.id(i + 1, j),
                q.id(i, j + 1),
                q.id(i + 1, j + 1),
            ] {
                let r = &mut range[v as usize];
                *r = [r[0].min(low), r[1].max(high)];
            }
        }
        self.error = [f64::sqrt(sum / cells.len() as f64), worst];
        range
    }
    pub(crate) fn count(&self) -> usize {
        let mut f: Vec<_> = self.patches.iter().map(|p| p.facet).collect();
        f.retain(|f| !self.caps.iter().any(|c| c.face.facet == *f));
        f.len() + self.caps.len()
    }
    pub(crate) fn mesh(&self) -> Mesh {
        let mut faces = vec![];
        for p in &self.patches {
            for j in 0..p.n[1] {
                for i in 0..p.n[0] {
                    let mut q = [
                        p.id(i, j),
                        p.id(i + 1, j),
                        p.id(i + 1, j + 1),
                        p.id(i, j + 1),
                    ];
                    let d = |a: usize, b: usize| {
                        norm2(sub(self.points[q[a] as usize], self.points[q[b] as usize]))
                    };
                    if d(0, 2) > d(1, 3) {
                        q.rotate_left(1)
                    }
                    faces.extend([[q[0], q[1], q[2]], [q[0], q[2], q[3]]]);
                }
            }
        }
        Mesh {
            vertices: self.points.clone(),
            faces,
        }
    }
}
