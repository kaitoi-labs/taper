//! A narrowing body under one height field, for dished keys and buttons.
//! Matching outlines rise from a flat base. The levels above the datum
//! follow the skin together, so the rim and its walls keep their shape.
use super::*;
use crate::mesh::{Mesh, Resolution};
mod clearance;

#[derive(Debug, Clone, PartialEq)]
pub struct Dish {
    levels: Vec<(f64, Vec<V>)>,
    /// First level on the skin. The ones below it stay flat.
    moving: usize,
    /// The top outline as a slab on the same skin. Only its upper face is used.
    top: Panel,
    pub(crate) volume: f64,
}

const SLAB: i64 = 1_000_000;
const MAX_ROWS: f64 = 64.;
/// Four symmetric pairs, exact for polynomials up to degree 15.
const GAUSS: [(f64, f64); 4] = [
    (0.1834346424956498, 0.362683783378362),
    (0.525532409916329, 0.3137066458778873),
    (0.7966664774136267, 0.2223810344533745),
    (0.9602898564975363, 0.1012285362903763),
];
fn integral(f: impl Fn(f64) -> f64) -> f64 {
    let pair = |(t, w): (f64, f64)| w * (f(0.5 - 0.5 * t) + f(0.5 + 0.5 * t));
    GAUSS.into_iter().map(pair).sum::<f64>() / 2.
}
fn along(a: V, b: V, t: f64) -> V {
    [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]
}
/// Bézier poles of the polynomial with these values at even steps.
fn poles(values: &[f64]) -> Vec<f64> {
    let n = values.len() - 1;
    let weight = |i: usize, t: f64| {
        let choose = (0..i).fold(1., |c, j| c * (n - j) as f64 / (j + 1) as f64);
        choose * t.powi(i as i32) * (1. - t).powi((n - i) as i32)
    };
    // The end poles are the end values. Solve for the others.
    let size = n - 1;
    let mut m: Vec<Vec<f64>> = (1..n)
        .map(|j| {
            let t = j as f64 / n as f64;
            let ends = values[0] * weight(0, t) + values[n] * weight(n, t);
            let known = values[j] - ends;
            (1..n).map(|i| weight(i, t)).chain([known]).collect()
        })
        .collect();
    for i in 0..size {
        let pivot = (i..size).max_by(|&x, &y| m[x][i].abs().total_cmp(&m[y][i].abs()));
        m.swap(i, pivot.unwrap());
        let row = m[i].clone();
        for (j, other) in m.iter_mut().enumerate() {
            if j != i {
                let s = other[i] / row[i];
                other.iter_mut().zip(&row).for_each(|(v, r)| *v -= s * r);
            }
        }
    }
    let inner = (0..size).map(|i| m[i][size] / m[i][i]);
    let ends = (values[0], values[n]);
    [ends.0].into_iter().chain(inner).chain([ends.1]).collect()
}
/// Whether `inner` stays within `outer`. They may share edges.
fn nested(outer: &[V], inner: &[V]) -> bool {
    let sides =
        |p: &[V]| -> Vec<[V; 2]> { (0..p.len()).map(|i| [p[i], p[(i + 1) % p.len()]]).collect() };
    let (outer, inner) = (sides(outer), sides(inner));
    let side = |[a, b]: [V; 2], p: V| cross(sub(b, a), sub(p, a)) / norm(sub(b, a));
    let on = |[a, b]: [V; 2], p: V| {
        let d = sub(b, a);
        let t = dot(sub(p, a), d) / dot(d, d);
        side([a, b], p).abs() < EPS && (-EPS..=1. + EPS).contains(&t)
    };
    let within = |p: V| {
        let odd = outer.iter().filter(|[a, b]| {
            (a[1] > p[1]) != (b[1] > p[1])
                && p[0] < a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1])
        });
        outer.iter().any(|&e| on(e, p)) || odd.count() % 2 == 1
    };
    let crossing = |e: [V; 2], f: [V; 2]| {
        let split = |[a, b]: [V; 2], [c, d]: [V; 2]| {
            let (u, v) = (side([a, b], c), side([a, b], d));
            u > EPS && v < -EPS || u < -EPS && v > EPS
        };
        split(e, f) && split(f, e)
    };
    inner.iter().all(|&e| {
        within(e[0]) && within(along(e[0], e[1], 0.5)) && !outer.iter().any(|&f| crossing(e, f))
    })
}

impl Dish {
    pub(crate) fn resolve(levels: &[(Length, Vec<[Length; 2]>)], form: &Form) -> Result<Self> {
        // The plain loft owns every check on the outlines themselves.
        crate::sweep::route::sections(levels, false, None, None, None)?;
        if levels.windows(2).any(|w| w[0].0 >= w[1].0) {
            return Err("skin needs loft levels in strictly rising order".into());
        }
        if levels.iter().any(|l| l.1.len() != levels[0].1.len()) {
            return Err("skin needs the same number of points in every loft profile".into());
        }
        let (high, outline) = levels.last().unwrap().clone();
        let slab = Blank::Polygon {
            heights: [Length::nanometres(high.nm() - SLAB)?, high],
            outline,
        };
        let skin = Form {
            datum: None,
            ..form.clone()
        };
        let top = Panel::resolve(&slab, &BTreeMap::new(), &skin)?;
        let datum = form.datum.unwrap_or(levels[0].0);
        if datum < levels[0].0 || datum >= high {
            return Err(
                "datum must lie from the first loft level up to just below the last".into(),
            );
        }
        let mut dish = Self {
            moving: levels.iter().position(|l| l.0 > datum).unwrap(),
            levels: levels
                .iter()
                .map(|(z, p)| (z.mm(), p.iter().map(|v| v.map(|x| x.mm())).collect()))
                .collect(),
            top,
            volume: 0.,
        };
        let [lo, hi] = dish.top.limits();
        let mut points = dish.levels[dish.moving..].iter().flat_map(|l| &l.1);
        if points.any(|p| (0..2).any(|k| p[k] < lo[k] - EPS || p[k] > hi[k] + EPS)) {
            return Err("skin grid must cover every loft level above the datum".into());
        }
        for i in dish.moving.max(1)..dish.levels.len() {
            if i > dish.moving && !nested(&dish.levels[i - 1].1, &dish.levels[i].1) {
                return Err(
                    "loft levels above the datum must narrow toward the top or stay the same size"
                        .into(),
                );
            }
            for k in 0..dish.count() {
                for s in 0..=64 {
                    let t = f64::from(s) / 64.;
                    if dish.at(i, k, t)[2] <= dish.at(i - 1, k, t)[2] + EPS {
                        return Err("skin pushes one loft level through the level below. Raise the top levels, lower the datum or make the skin shallower".into());
                    }
                }
            }
        }
        let poles = dish.top.grid.iter().flatten().map(|p| p[2]);
        let least = poles.fold(f64::INFINITY, f64::min);
        if dish.levels.last().unwrap().0 + least <= dish.levels[dish.moving - 1].0 + EPS {
            return Err("skin must leave the top above the fixed loft levels. Raise the top or reduce negative offsets".into());
        }
        if !dish.clear() {
            return Err("skin makes a wall pass through the top or another wall. Reduce the twist or lean, or make the skin shallower".into());
        }
        dish.volume = dish.measure();
        if !(dish.volume.is_finite() && dish.volume > 0.) {
            return Err("invalid dished volume".into());
        }
        Ok(dish)
    }
    pub(crate) fn count(&self) -> usize {
        self.levels[0].1.len()
    }
    pub(crate) fn heights(&self) -> impl Iterator<Item = f64> + '_ {
        self.levels.iter().map(|l| l.0)
    }
    pub(crate) fn rows(&self) -> usize {
        self.levels.len()
    }
    pub(crate) fn follows(&self, level: usize) -> bool {
        level >= self.moving
    }
    pub(crate) fn datum(&self) -> f64 {
        self.levels[self.moving - 1].0
    }
    pub(crate) fn poles(&self) -> &[Vec<Point>] {
        &self.top.grid
    }
    /// The top as an interface on the grid: facing up, level and bounds.
    pub(crate) fn interface(&self) -> (bool, f64, V, V) {
        let (z, rim) = self.levels.last().unwrap();
        let bound = |pick: fn(f64, f64) -> f64| {
            let start = rim[0];
            rim.iter()
                .fold(start, |a, b| [pick(a[0], b[0]), pick(a[1], b[1])])
        };
        (true, *z, bound(f64::min), bound(f64::max))
    }
    pub(crate) fn extent(&self) -> f64 {
        let points = self.levels.iter().flat_map(|l| &l.1);
        points.map(|p| norm(*p)).fold(0., f64::max)
    }
    /// A point on edge `k` of one level, `t` from 0 to 1.
    pub(crate) fn at(&self, level: usize, k: usize, t: f64) -> Point {
        let (z, p) = &self.levels[level];
        let v = along(p[k], p[(k + 1) % p.len()], t);
        let lift = if self.follows(level) {
            self.top.value(v, false)
        } else {
            0.
        };
        [v[0], v[1], z + lift]
    }
    /// A point on the straight line between two levels, `v` from 0 below to 1.
    fn wall(&self, level: usize, k: usize, v: f64, t: f64) -> Point {
        let (p, q) = (self.at(level - 1, k, t), self.at(level, k, t));
        std::array::from_fn(|i| p[i] + v * (q[i] - p[i]))
    }
    /// How far a straight link across a wall strays from it.
    fn bow(&self, level: usize, k: usize, v: [f64; 2], t: [f64; 2]) -> f64 {
        let ends = [0, 1].map(|i| self.wall(level, k, v[i], t[i]));
        [0.25, 0.5, 0.75].into_iter().fold(0., |worst: f64, w| {
            let mix = |a: f64, b: f64| a + w * (b - a);
            let link: Point = std::array::from_fn(|i| mix(ends[0][i], ends[1][i]));
            let v = mix(v[0], v[1]);
            // The wall below the same spot of the plan.
            let (a, b) = (self.wall(level, k, v, 0.), self.wall(level, k, v, 1.));
            let run = sub(xy(b), xy(a));
            let t = dot(sub(xy(link), xy(a)), run) / dot(run, run);
            let near = self.wall(level, k, v, t);
            let [back, front] = [-1e-3, 1e-3].map(|d| self.wall(level, k, v, t + d));
            let (low, high) = (self.at(level - 1, k, t), self.at(level, k, t));
            let n = crate::mesh::cross(crate::mesh::sub(front, back), crate::mesh::sub(high, low));
            let size = n.iter().map(|x| x * x).sum::<f64>().sqrt();
            let gap = crate::mesh::sub(link, near);
            worst.max(((0..3).map(|i| gap[i] * n[i]).sum::<f64>() / size).abs())
        })
    }
    /// Bézier poles of that edge. A height field of degree (n, m) has
    /// degree n + m along a straight line.
    pub(crate) fn curve(&self, level: usize, k: usize) -> Vec<Point> {
        if !self.follows(level) {
            return vec![self.at(level, k, 0.), self.at(level, k, 1.)];
        }
        let n = self.top.grid[0].len() + self.top.grid.len() - 2;
        let part = |i: usize| i as f64 / n as f64;
        let heights: Vec<_> = (0..=n).map(|i| self.at(level, k, part(i))[2]).collect();
        let (a, b) = (self.at(level, k, 0.), self.at(level, k, 1.));
        let pole = |(i, z)| {
            let [x, y] = along(xy(a), xy(b), part(i));
            [x, y, z]
        };
        poles(&heights).into_iter().enumerate().map(pole).collect()
    }
    // Flux of (0, 0, z) through the bottom, the walls and the top.
    fn measure(&self) -> f64 {
        let area = |p: &[V]| {
            let n = p.len();
            (0..n).map(|i| cross(p[i], p[(i + 1) % n])).sum::<f64>() / 2.
        };
        let (z0, base) = &self.levels[0];
        let (z1, rim) = self.levels.last().unwrap();
        let caps = self.top.stock.boundary.faces.iter();
        let upper = caps.filter(|f| f.cap == Some(true));
        let edges = upper.flat_map(|f| f.rings.iter().flatten());
        let lift: f64 = edges.map(|&e| self.top.displacement(e)).sum();
        let mut sum = z1 * area(rim) + lift - z0 * area(base);
        for i in 1..self.levels.len() {
            for k in 0..self.count() {
                let next = (k + 1) % self.count();
                let [a, b] = [i - 1, i].map(|l| [self.levels[l].1[k], self.levels[l].1[next]]);
                sum += integral(|t| {
                    let (p, q) = (self.at(i - 1, k, t), self.at(i, k, t));
                    let up = sub(xy(q), xy(p));
                    integral(|v| {
                        let run = along(sub(a[1], a[0]), sub(b[1], b[0]), v);
                        (p[2] + v * (q[2] - p[2])) * cross(run, up)
                    })
                });
            }
        }
        sum
    }
    /// The skin's own normal on the curved top. Walls keep theirs.
    pub(crate) fn normal(&self, v: Point, n: Point) -> Point {
        let high = self.levels.last().unwrap().0;
        let [lo, hi] = self.top.limits();
        if (0..2).any(|k| v[k] < lo[k] - EPS || v[k] > hi[k] + EPS)
            || (v[2] - high - self.top.value(xy(v), false)).abs() > EPS
        {
            return n;
        }
        let up = self.top.normal(v, [0., 0., 1.]);
        let size = up.iter().map(|x| x * x).sum::<f64>().sqrt();
        let facing = (0..3).map(|i| up[i] * n[i]).sum::<f64>() / size;
        if facing > 0.94 {
            up
        } else {
            n
        }
    }
    pub(crate) fn mesh(&self, mut q: Resolution) -> Result<Mesh> {
        // Lower levels are longer than the rim that sets the subdivision.
        let length = |level: usize, k: usize| {
            let p = &self.levels[level].1;
            norm(sub(p[(k + 1) % p.len()], p[k]))
        };
        let last = self.levels.len() - 1;
        let ratio = (0..self.count())
            .flat_map(|k| (self.moving..last).map(move |i| (i, k)))
            .map(|(i, k)| length(i, k) / length(last, k))
            .fold(1., f64::max);
        q.adaptive = q.adaptive.map(|sag| sag / ratio.min(2.).powi(2));
        for _ in 0..5 {
            let mesh = self.sample(q)?;
            if q.adaptive.is_none() || (mesh.volume() / self.volume - 1.).abs() <= 0.0049 {
                return Ok(mesh);
            }
            q.adaptive = q.adaptive.map(|sag| sag * 0.5);
        }
        Err("dished mesh volume failed to converge".into())
    }
    fn sample(&self, q: Resolution) -> Result<Mesh> {
        let slab = self.top.mesh(q)?;
        let last = self.levels.len() - 1;
        let (high, rim) = &self.levels[last];
        let upper = |p: &Point| (p[2] - high - self.top.value(xy(*p), false)).abs() < 1e-6;
        let mut mesh = Mesh::default();
        let mut ids = BTreeMap::new();
        let mut open = BTreeSet::new();
        for face in &slab.faces {
            if !face.iter().all(|&i| upper(&slab.vertices[i as usize])) {
                continue;
            }
            let face = face.map(|i| {
                *ids.entry(i).or_insert_with(|| {
                    mesh.vertices.push(slab.vertices[i as usize]);
                    mesh.vertices.len() as u32 - 1
                })
            });
            for i in 0..3 {
                let (a, b) = (face[i], face[(i + 1) % 3]);
                if !open.remove(&(b, a)) {
                    open.insert((a, b));
                }
            }
            mesh.faces.push(face);
        }
        // Walk the rim once. Each sample belongs to one outline edge, and
        // every moving level repeats the same positions along that edge.
        let next: BTreeMap<_, _> = open.into_iter().collect();
        let point = |i: u32| xy(mesh.vertices[i as usize]);
        let same = |i: u32, p: V| norm(sub(point(i), p)) < 1e-9;
        let start = next.keys().copied().find(|&i| same(i, rim[0]));
        let start = start.ok_or("dished rim lost its first corner")?;
        let n = self.count();
        let mut chain = vec![];
        let mut spans = vec![];
        let mut at = start;
        for k in 0..n {
            let (a, b) = (rim[k], rim[(k + 1) % n]);
            let corner = at;
            loop {
                let d = sub(b, a);
                let t = dot(sub(point(at), a), d) / dot(d, d);
                let t = if at == corner { 0. } else { t.clamp(0., 1.) };
                chain.push((k, t, at));
                at = *next.get(&at).ok_or("dished rim is open")?;
                if same(at, b) || chain.len() > next.len() {
                    break;
                }
            }
        }
        if at != start || chain.len() != next.len() {
            return Err("dished rim did not close".into());
        }
        let mut ids: Vec<u32> = chain.iter().map(|c| c.2).collect();
        let mut chain: Vec<_> = chain.iter().map(|c| (c.0, c.1)).collect();
        let add = |mesh: &mut Mesh, p: Point| {
            mesh.vertices.push(p);
            mesh.vertices.len() as u32 - 1
        };
        // A wall is straight between its levels but can twist. Work down
        // from the rim. Rows across a wall bound the bow of the diagonals,
        // with some room for the curve of the rim itself.
        let sag = q.adaptive.map(|sag| 0.7 * sag);
        for level in (1..=last).rev() {
            let m = chain.len();
            let end = |j: usize| {
                if j + 1 == m || chain[j + 1].0 != chain[j].0 {
                    1.
                } else {
                    chain[j + 1].1
                }
            };
            let twist = (0..m).map(|j| self.bow(level, chain[j].0, [0., 1.], [chain[j].1, end(j)]));
            let rows = sag.map_or(1., |sag| {
                (twist.fold(0., f64::max) / sag).ceil().clamp(1., MAX_ROWS)
            });
            let strip = |mesh: &mut Mesh, low: &[u32], high: &[u32]| {
                for j in 0..m {
                    let i = (j + 1) % m;
                    mesh.faces.push([low[j], low[i], high[i]]);
                    mesh.faces.push([low[j], high[i], high[j]]);
                }
            };
            let step = 1. / rows;
            for row in (1..rows as usize).rev() {
                let v = row as f64 * step;
                let low: Vec<_> = chain
                    .iter()
                    .map(|&(k, t)| add(&mut mesh, self.wall(level, k, v, t)))
                    .collect();
                strip(&mut mesh, &low, &ids);
                ids = low;
            }
            if self.follows(level - 1) {
                let low: Vec<_> = chain
                    .iter()
                    .map(|&(k, t)| add(&mut mesh, self.at(level - 1, k, t)))
                    .collect();
                strip(&mut mesh, &low, &ids);
                ids = low;
                continue;
            }
            // A flat level needs only its corners unless a fan would leave
            // the wall. Then its edge takes every sample from above.
            let limit = sag.unwrap_or(EPS).max(EPS);
            let starts: Vec<_> = (0..m).filter(|&j| chain[j].1 == 0.).chain([m]).collect();
            let (mut next, mut low) = (vec![], vec![]);
            for (k, w) in starts.windows(2).enumerate() {
                let middle = (w[0]..w[1]).find(|&j| chain[j].1 + end(j) >= 1.).unwrap();
                let fan = (w[0]..w[1]).all(|j| {
                    let foot = if j <= middle { 0. } else { 1. };
                    self.bow(level, k, [0., step], [foot, chain[j].1]) <= limit
                }) && self.bow(level, k, [0., step], [1., chain[middle].1]) <= limit;
                let kept = if fan { w[0]..w[0] + 1 } else { w[0]..w[1] };
                let base = low.len();
                for &(k, t) in &chain[kept] {
                    next.push((k, t));
                    low.push(add(&mut mesh, self.at(level - 1, k, t)));
                }
                // The next corner is not there yet. Close the last edge later.
                spans.push((w[0]..w[1], middle, fan, base));
            }
            for (span, middle, fan, base) in spans.drain(..) {
                for j in span.clone() {
                    let up = ids[(j + 1) % m];
                    let corner = |i: usize| low[i % low.len()];
                    if fan {
                        if j == middle {
                            mesh.faces.push([corner(base), corner(base + 1), ids[j]]);
                        }
                        let foot = corner(if j >= middle { base + 1 } else { base });
                        mesh.faces.push([foot, up, ids[j]]);
                    } else {
                        let [a, b] = [0, 1].map(|n| corner(base + j - span.start + n));
                        mesh.faces.push([a, b, up]);
                        mesh.faces.push([a, up, ids[j]]);
                    }
                }
            }
            (chain, ids) = (next, low);
        }
        crate::turn::prism::planar_end(&mut mesh, ids, false)?;
        mesh.validate()?;
        Ok(mesh)
    }
}
