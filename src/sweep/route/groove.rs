//! Cut disjoint recesses in the angle/height space of a single wall.
//! Each angular station is shared by both neighbors, including at zero.
//! CAD trims the original wall independently of mesh sampling.
use super::{
    rib::{wall, Wall},
    *,
};
use crate::{design::Groove, eval::Solid, mesh::dot};
use std::{collections::BTreeMap, sync::Arc};
mod lip;

#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    pub(crate) cuts: Vec<(String, Groove)>,
    pub(crate) mesh: Mesh,
    pub(crate) host: Arc<Solid>,
    pub(crate) loops: Vec<Loop>,
    // Start and end of a trim-free meridian interval, in degrees.
    pub(crate) seam: Option<Pair>,
}

const LIMIT: &str = "groove sampling limit. Reduce the span, bends or number of repeats";
const SEPARATE: &str = "keep groove outlines simple and disjoint, including across 360deg";
const COLLAPSE: &str = "groove folds across the wall. Reduce depth or use a gentler bend";
const TOL: f64 = 1e-7;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Loop {
    pub(crate) edges: Vec<Pair>,
    pub(crate) floor: Vec<Pair>,
    pub(crate) radius: f64,
    pub(crate) depth: f64,
}

// Put the seam between cuts. An opening that covers the entire longitude
// range together with its neighbours still has the shared faceted boundary.
fn seam(loops: &[Loop]) -> Option<Pair> {
    let mut spans = Vec::new();
    for c in loops {
        let lo = c.edges.iter().map(|v| v[0]).fold(f64::INFINITY, f64::min);
        let hi = c
            .edges
            .iter()
            .map(|v| v[0])
            .fold(f64::NEG_INFINITY, f64::max);
        spans.push([lo, hi]);
    }
    spans.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut prev = spans.iter().map(|s| s[1]).fold(0., f64::max) - 360.;
    let mut gap = [0., 0.];
    for [a, b] in spans {
        if a - prev > gap[1] - gap[0] {
            gap = [prev, a];
        }
        prev = prev.max(b);
    }
    let pad = ((gap[1] - gap[0]) * 0.25).min(12.);
    (pad > 0.1).then_some([gap[1] - pad, gap[0] + 360. + pad])
}

fn outlines(
    wall: &Wall,
    cuts: &[(String, Groove)],
    low: f64,
    high: f64,
    radius: f64,
) -> Result<Vec<Loop>> {
    let mut loops = Vec::new();
    let mut remaining = 2048usize;
    for (name, g) in cuts {
        let depth = g.depth.positive("groove depth")?.mm();
        if depth >= radius || !(2..=32).contains(&g.trace.len()) {
            return Err(format!(
                "{name}: choose a depth below the smallest radius and 2 to 32 points"
            ));
        }
        let mut ring: Vec<_> = g
            .trace
            .iter()
            .map(|&(a, z)| [f64::from(a) / 1000., z.mm()])
            .collect();
        if let Some(w) = g.width {
            let width = w.positive("groove width")?.mm();
            if ring.windows(2).any(|p| p[0][0] >= p[1][0]) {
                return Err(format!("{name}: use increasing angles with groove width"));
            }
            for i in (0..ring.len()).rev() {
                let [a, z] = ring[i];
                ring.push([a, z + width]);
            }
        }
        for i in 0..ring.len() {
            let [a, b, c] = [0, 1, 2].map(|j| ring[(i + j) % ring.len()]);
            let (x, y) = ([a[0] - b[0], a[1] - b[1]], [c[0] - b[0], c[1] - b[1]]);
            if a == b || (det(x, y).abs() < 1e-12 && x[0] * y[0] + x[1] * y[1] > 0.) {
                return Err(format!(
                    "{name}: omit duplicate points and backtracking edges"
                ));
            }
        }
        let (count, pitch) = g.repeat.unwrap_or((1, Length::default()));
        if !(1..=64).contains(&count) || (g.repeat.is_some() && pitch.nm() <= 0) {
            return Err(format!("{name}: use 1 to 64 grooves at a positive pitch"));
        }
        let min = ring.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
        let offset = min.div_euclid(360.) * 360.;
        if ring.len() < 3 || ring.iter().any(|p| p[0] - min >= 360.) {
            return Err(format!("{name}: give a closed outline with at least 3 points, less than one turn, or specify width"));
        }
        for j in 0..count {
            remaining = remaining.checked_sub(ring.len()).ok_or(LIMIT)?;
            let mut edges = Vec::new();
            for &[a, z] in &ring {
                let h = z + f64::from(j) * pitch.mm();
                if h <= low + TOL || h >= high - TOL {
                    return Err(format!(
                        "{name}: keep groove {} inside {low}..{high}mm",
                        j + 1
                    ));
                }
                edges.push([a - offset, h]);
            }
            let r = g
                .round
                .map(|v| v.positive("groove round").map(|v| v.mm()))
                .transpose()?
                .unwrap_or(0.);
            if r >= depth {
                return Err(format!(
                    "{name}: use a lip radius smaller than the groove depth"
                ));
            }
            let n = edges.len();
            if (0..n)
                .map(|i| det(edges[i], edges[(i + 1) % n]))
                .sum::<f64>()
                < 0.
            {
                edges.reverse()
            }
            let floor = if r > 0. {
                lip::inset(wall, &edges, r).map_err(|e| format!("{name}: {e}"))?
            } else {
                edges.clone()
            };
            loops.push(Loop {
                edges,
                depth,
                floor,
                radius: r,
            });
        }
    }
    Ok(loops)
}

// Cut each polygon by the open angular slab. Between two consecutive
// authored angles its boundary is linear and no vertex can hide inside.
#[derive(Clone, Copy)]
struct Span {
    low: Pair,
    high: Pair,
    layer: usize,
}

fn slab(cuts: &[&[Pair]], a: f64, b: f64, low: f64, high: f64) -> Result<Vec<Span>> {
    let mut intervals = vec![];
    for (i, c) in cuts.iter().enumerate() {
        let mut hits = Vec::new();
        for (&p, &q) in c.iter().zip(c.iter().cycle().skip(1)) {
            let ([x, y], [u, v]) = if p[0] < q[0] { (p, q) } else { (q, p) };
            if x == u {
                continue;
            }
            let shift = if x > (a + b) * 0.5 { 360. } else { 0. };
            let mid = (a + b) * 0.5 + shift;
            if mid <= x || mid >= u {
                continue;
            }
            hits.push([a, b].map(|s| y + (v - y) * ((s + shift - x) / (u - x))));
        }
        hits.sort_by(|p, q| (p[0] + p[1]).total_cmp(&(q[0] + q[1])));
        if hits.len() % 2 != 0 {
            return Err(SEPARATE.into());
        }
        for pair in hits.as_chunks::<2>().0 {
            intervals.push(Span {
                low: pair[0],
                high: pair[1],
                layer: i + 1,
            });
        }
    }
    intervals.sort_by(|s, t| (s.low[0] + s.low[1]).total_cmp(&(t.low[0] + t.low[1])));
    let mut last = [low; 2];
    let mut out = vec![];
    for span in intervals {
        out.push(Span {
            low: last,
            high: span.low,
            layer: 0,
        });
        last = span.high;
        out.push(span);
    }
    out.push(Span {
        low: last,
        high: [high; 2],
        layer: 0,
    });
    for s in &out {
        let [l, r] = [0, 1].map(|k| s.high[k] - s.low[k]);
        if l < -TOL || r < -TOL || l + r < TOL {
            return Err(SEPARATE.into());
        }
    }
    Ok(out)
}

struct Grid<'a> {
    wall: Wall<'a>,
    cuts: &'a [Loop],
    uv: Vec<Pair>,
    mesh: Mesh,
    ids: BTreeMap<(usize, usize), u32>,
    rims: BTreeMap<(usize, usize), usize>,
    ends: Pair,
    floor: Option<usize>,
}
impl Grid<'_> {
    fn point(&mut self, id: usize, layer: usize) -> Result<u32> {
        if let Some(&i) = self.ids.get(&(id, layer)) {
            return Ok(i);
        }
        let [a, z] = self.uv[id];
        let [p, n] = self.wall.sample(a, z);
        let p = if layer == 0 {
            p
        } else {
            let d = self.cuts[layer - 1].depth;
            let q: Point = std::array::from_fn(|k| p[k] - d * n[k]);
            if q[2] <= self.ends[0] || q[2] >= self.ends[1] {
                return Err(COLLAPSE.into());
            }
            q
        };
        let i = self.mesh.vertices.len() as u32;
        self.mesh.vertices.push(p);
        self.ids.insert((id, layer), i);
        Ok(i)
    }
    fn face(&mut self, ids: [usize; 3], layer: usize) -> Result<()> {
        let [a, b, c] = ids;
        if layer == 0 || self.floor.is_some() || self.cuts[layer - 1].radius == 0. {
            let tri = [
                self.point(a, layer)?,
                self.point(b, layer)?,
                self.point(c, layer)?,
            ];
            let [p, q, r] = tri.map(|i| self.mesh.vertices[i as usize]);
            let [u, v] = self.uv[a];
            if dot(cross(sub(q, p), sub(r, p)), self.wall.sample(u, v)[1]) <= 1e-12 {
                return Err(format!("{COLLAPSE} near {u:.3}deg, {v:.3}mm"));
            }
            self.mesh.faces.push(tri);
        }
        if layer != 0 {
            for (x, y) in [(a, b), (b, c), (c, a)] {
                match self.rims.remove(&(y, x)) {
                    Some(k) if k != layer => return Err(SEPARATE.into()),
                    Some(_) => (),
                    None => {
                        self.rims.insert((x, y), layer);
                    }
                }
            }
        }
        Ok(())
    }
    fn strip(&mut self, cols: [std::ops::Range<usize>; 2], s: &Span) -> Result<()> {
        let mut r = [0, 1].map(|k| {
            let col = &self.uv[cols[k].clone()];
            let find = |z| cols[k].start + col.partition_point(|p| p[1] < z - TOL);
            find(s.low[k])..find(s.high[k])
        });
        let [left, right] = &mut r;
        while left.start < left.end || right.start < right.end {
            let (l, h) = (left.start, right.start);
            let advance = right.start >= right.end
                || (left.start < left.end
                    && (self.uv[l + 1][1] - self.uv[h][1]).abs()
                        <= (self.uv[h + 1][1] - self.uv[l][1]).abs());
            if advance {
                left.start += 1;
            } else {
                right.start += 1;
            }
            self.face([l, h, if advance { l + 1 } else { h + 1 }], s.layer)?;
        }
        Ok(())
    }
}

// Preserve the authored corners, even where a floor ends on a vertical
// edge. Add intermediate heights only where the smooth rail needs them.
fn levels(wall: &Wall, angle: f64, mut z: Vec<f64>, depth: f64) -> Result<Vec<f64>> {
    z.sort_by(f64::total_cmp);
    z.dedup_by(|a, b| (*a - *b).abs() <= TOL);
    if let Wall::Loft(r, stations) = wall {
        let base = z.clone();
        for level in &stations[1..stations.len() - 1] {
            if level[2] > base[0]
                && level[2] < *base.last().unwrap()
                && base.iter().all(|h| (level[2] - h).abs() > 0.01)
            {
                z.push(level[2])
            }
        }
        z.sort_by(f64::total_cmp);
        if !r.curves.is_empty() {
            // A small change in surface normal can bend an offset floor
            // more sharply than the visible wall. Sample the actual layer.
            let tolerance = if depth > 0. { 0.003 } else { 0.025 };
            let at = |h| -> Point {
                let [p, n] = wall.sample(angle, h);
                std::array::from_fn(|k| p[k] - depth * n[k])
            };
            for _ in 0..10 {
                if z.len() > 512 {
                    return Err(LIMIT.into());
                }
                let mut out = vec![z[0]];
                for w in z.windows(2) {
                    let (p, q) = (at(w[0]), at(w[1]));
                    if [0.25, 0.5, 0.75].iter().any(|&t| {
                        let m = at(w[0] + (w[1] - w[0]) * t);
                        norm(std::array::from_fn(|k| m[k] - (p[k] + (q[k] - p[k]) * t))) > tolerance
                    }) {
                        out.push((w[0] + w[1]) * 0.5)
                    }
                    out.push(w[1]);
                }
                if out.len() == z.len() {
                    return Ok(z);
                }
                z = out;
            }
            return Err(LIMIT.into());
        }
    }
    Ok(z)
}

fn surface(
    grid: &mut Grid,
    cuts: &[&[Pair]],
    step: f64,
    budget: &mut usize,
) -> Result<Vec<std::ops::Range<usize>>> {
    let [low, high] = grid.ends;
    let mut angles: Vec<_> = cuts
        .iter()
        .flat_map(|c| c.iter().map(|p| p[0].rem_euclid(360.)))
        .collect();
    // A steep cut can run through several changes of cross section in a
    // single angular step. Refine that boundary before filling the slabs.
    if let Wall::Loft(_, levels) = &grid.wall {
        let dz = ((high - low) / 48.).max(0.25);
        for c in cuts {
            for (&[x, y], &[u, v]) in c.iter().zip(c.iter().cycle().skip(1)) {
                if x == u || y == v {
                    continue;
                }
                let n = ((v - y).abs() / dz).ceil() as usize;
                for j in 1..n {
                    angles.push((x + (u - x) * (j as f64 / n as f64)).rem_euclid(360.));
                }
                for h in levels
                    .iter()
                    .map(|p| p[2])
                    .filter(|&z| z > y.min(v) && z < y.max(v))
                {
                    angles.push((x + (u - x) * ((h - y) / (v - y))).rem_euclid(360.));
                }
            }
        }
    }
    if grid.floor.is_some() {
        let a = cuts[0].iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
        let b = cuts[0]
            .iter()
            .map(|p| p[0])
            .fold(f64::NEG_INFINITY, f64::max);
        for v in &mut angles {
            if *v < a - TOL {
                *v += 360.
            }
        }
        angles.extend(
            [90., 180., 270., 360., 450., 540., 630.]
                .into_iter()
                .filter(|t| *t > a && *t < b),
        );
    } else {
        angles.extend([0., 90., 180., 270., 360.]);
    }
    angles.sort_by(f64::total_cmp);
    angles.dedup_by(|a, b| (*a - *b).abs() < TOL);
    let mut us = vec![angles[0]];
    for pair in angles.windows(2) {
        let span = pair[1] - pair[0];
        let n = (span / step).ceil() as usize;
        if n > 512 || us.len() + n > 513 {
            return Err(LIMIT.into());
        }
        for i in 1..=n {
            us.push(pair[0] + span * (i as f64 / n as f64));
        }
    }
    let slabs = us
        .windows(2)
        .map(|p| slab(cuts, p[0], p[1], low, high))
        .collect::<Result<Vec<_>>>()?;
    let n = slabs.len();
    let mut cols = vec![];
    for i in 0..n + usize::from(grid.floor.is_some()) {
        let mut z = vec![];
        for k in 0..2 {
            if grid.floor.is_some() && (i < k || i - k == n) {
                continue;
            }
            let s = &slabs[(i + n - k) % n];
            for span in s {
                if grid.floor.is_none() || span.layer > 0 {
                    z.extend([span.low[k], span.high[k]])
                }
            }
        }
        let start = grid.uv.len();
        if z.is_empty() {
            return Err(COLLAPSE.into());
        }
        let heights = levels(
            &grid.wall,
            us[i],
            z,
            grid.floor.map_or(0., |l| grid.cuts[l - 1].depth),
        )?;
        *budget = budget.checked_sub(heights.len()).ok_or(LIMIT)?;
        grid.uv.extend(heights.into_iter().map(|h| [us[i], h]));
        cols.push(start..grid.uv.len());
    }
    for (i, spans) in slabs.iter().enumerate() {
        for s in spans {
            let mut span = *s;
            if let Some(layer) = grid.floor {
                if s.layer == 0 {
                    continue;
                }
                span.layer = layer;
            }
            grid.strip([cols[i].clone(), cols[(i + 1) % cols.len()].clone()], &span)?;
        }
    }
    Ok(cols)
}

pub(crate) fn build(
    host: &Arc<Solid>,
    plans: Vec<(String, Groove)>,
    budget: &mut usize,
) -> Result<Body> {
    let (wall, low, high, radius) = wall(host)?;
    let cuts = outlines(&wall, &plans, low, high, radius)?;
    let extent = match &wall {
        Wall::Round(r) => *r,
        Wall::Loft(_, v) => v.iter().map(|p| p[0].max(p[1]) * 0.5).fold(0., f64::max),
    };
    let step = (0.16 / extent).sqrt().to_degrees().min(6.);
    let mut grid = Grid {
        wall,
        floor: None,
        cuts: &cuts,
        mesh: Mesh::default(),
        rims: BTreeMap::new(),
        uv: vec![],
        ids: BTreeMap::new(),
        ends: [low, high],
    };
    let rounded = cuts.iter().any(|q| q.radius > 0.);
    let step = if rounded { step * 0.54 } else { step };
    let outlines: Vec<_> = cuts.iter().map(|c| c.edges.as_slice()).collect();
    let cols = surface(&mut grid, &outlines, step, budget)?;
    let mut upper = vec![vec![]; cuts.len()];
    // Only the perimeter of each floor remains. Bridge to the untouched
    // lip with shared indices. No overlapping sheets or internal caps.
    let mut seen = vec![false; cuts.len()];
    let mut used = vec![false; grid.uv.len()];
    for ((a, b), layer) in std::mem::take(&mut grid.rims) {
        if used[a] {
            return Err(SEPARATE.into());
        }
        used[a] = true;
        seen[layer - 1] = true;
        if cuts[layer - 1].radius > 0. {
            upper[layer - 1].push(a);
            continue;
        }
        let (p, q) = (grid.point(a, layer)?, grid.point(b, layer)?);
        let (x, y) = (grid.point(a, 0)?, grid.point(b, 0)?);
        grid.mesh.faces.extend([[q, p, x], [q, x, y]]);
    }
    if seen.contains(&false) {
        return Err(SEPARATE.into());
    }
    for (i, c) in cuts.iter().enumerate().filter(|(_, c)| c.radius > 0.) {
        grid.floor = Some(i + 1);
        surface(&mut grid, &[&c.floor], step, budget)?;
        let bottom = std::mem::take(&mut grid.rims)
            .into_keys()
            .map(|(a, _)| a)
            .collect::<Vec<_>>();
        lip::bridge(&mut grid, c, &upper[i], &bottom, i + 1, budget)?;
    }
    for end in [false, true] {
        let ring = cols
            .iter()
            .map(|r| grid.point(if end { r.end - 1 } else { r.start }, 0))
            .collect::<Result<Vec<_>>>()?;
        crate::turn::prism::planar_end(&mut grid.mesh, ring, end)?;
    }
    grid.mesh.validate()?;
    if grid.mesh.volume() <= 0. {
        return Err(COLLAPSE.into());
    }
    Ok(Body {
        mesh: grid.mesh,
        cuts: plans,
        host: Arc::clone(host),
        seam: seam(&cuts),
        loops: cuts,
    })
}
