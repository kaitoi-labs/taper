//! Per-corner texture coordinates for optional mesh exports. Work on the
//! original connectivity, before splitting smooth vertices for the renderer.
use super::*;
use std::{array::from_fn, collections::HashMap};

mod pack;
pub(crate) mod paint;
mod strips;

type Uv = [f64; 2];
type Polygon = [u32; 4];
pub(crate) type Corners = [[f32; 2]; 4];

#[derive(Clone, PartialEq)]
struct Island {
    faces: Vec<usize>,
    size: Uv,
}

#[derive(PartialEq)]
struct Charts {
    original: Option<Box<Self>>,
    faces: Vec<[Uv; 4]>,
    islands: Vec<Island>,
}

fn unit(p: Point) -> Point {
    let len = dot(p, p).sqrt().max(f64::MIN_POSITIVE);
    p.map(|v| v / len)
}

fn axis(n: Point) -> usize {
    let [x, y, z] = n.map(f64::abs);
    if z + 1e-10 >= x.max(y) {
        2
    } else {
        usize::from(y > x + 1e-10)
    }
}

struct Surface<'a> {
    mesh: &'a Mesh,
    cells: &'a [Polygon],
    normals: Vec<Point>,
    adjacent: Vec<[usize; 4]>,
}

pub(super) fn coordinates(
    batch: &Batch,
    side: usize,
    scene: &Scene,
    flip_v: bool,
    cache: Option<&mut MeshCache>,
    visit: impl Fn(usize, &Instance, &mut dyn FnMut(Polygon)),
) -> Result<Vec<Vec<Corners>>> {
    let mut shapes = Vec::with_capacity(batch.shapes.len());
    let mut trials = Vec::with_capacity(batch.shapes.len());
    let mut cells = vec![];
    // Batch assigns shape IDs in order of first appearance.
    for (part, &id) in scene.parts().iter().zip(&batch.indices) {
        if id < shapes.len() {
            continue;
        }
        if id != shapes.len() {
            return Err("Missing mesh for UV atlas".into());
        }
        cells.clear();
        visit(id, part, &mut |q| cells.push(q));
        let surface = Surface::new(&batch.shapes[id], &cells);
        let charts = surface.charts()?;
        trials.push(surface.strips(part, &charts, batch.indices.len() == 1));
        shapes.push(charts);
    }
    // Test the actual inputs to the packer after all neighbor corrections.
    // The only per-placement transform used by packing is handedness.
    let Some(cache) = cache else {
        return Ok(pack::pack(&shapes, &trials, &batch.indices, side, scene, flip_v)?.uv);
    };
    let reflected = scene
        .parts()
        .iter()
        .map(|p| p.frame.reflected)
        .collect::<Vec<_>>();
    if let Some(last) = &cache.atlas {
        if last.side == side
            && last.flip_v == flip_v
            && last.ids == batch.indices
            && last.reflected == reflected
            && last.shapes == shapes
            && last.trials == trials
        {
            cache.reused_atlas = true;
            return Ok(last.uv.clone());
        }
    }
    cache.atlas = None;
    let uv = pack::pack(&shapes, &trials, &batch.indices, side, scene, flip_v)?.uv;
    let size = storage(&shapes)
        + storage(&trials)
        + shapes
            .iter()
            .chain(trials.iter().flatten())
            .map(Charts::buffers)
            .sum::<usize>()
        + std::mem::size_of_val(&batch.indices[..])
        + storage(&reflected)
        + storage(&uv)
        + uv.iter().map(storage).sum::<usize>();
    if size <= 32 * 1024 * 1024 {
        cache.atlas = Some(Box::new(Packed {
            shapes,
            trials,
            side,
            flip_v,
            ids: batch.indices.clone(),
            reflected,
            uv: uv.clone(),
        }));
    }
    Ok(uv)
}

pub(super) struct Packed {
    shapes: Vec<Charts>,
    trials: Vec<Option<Charts>>,
    ids: Vec<usize>,
    reflected: Vec<bool>,
    side: usize,
    flip_v: bool,
    uv: Vec<Vec<Corners>>,
}
fn storage<T>(v: &Vec<T>) -> usize {
    v.capacity() * std::mem::size_of::<T>()
}
impl Charts {
    fn buffers(&self) -> usize {
        storage(&self.faces)
            + storage(&self.islands)
            + self
                .islands
                .iter()
                .map(|i| storage(&i.faces))
                .sum::<usize>()
            + self
                .original
                .as_ref()
                .map_or(0, |c| std::mem::size_of::<Self>() + c.buffers())
    }
}

impl Charts {
    fn empty(count: usize) -> Self {
        Self {
            faces: vec![[[0.; 2]; 4]; count],
            islands: vec![],
            original: None,
        }
    }
}

impl<'a> Surface<'a> {
    fn new(mesh: &'a Mesh, cells: &'a [Polygon]) -> Self {
        let mut edges = HashMap::new();
        let mut adjacent = vec![[usize::MAX; 4]; cells.len()];
        let mut normals = Vec::with_capacity(cells.len());
        for (i, &cell) in cells.iter().enumerate() {
            let [a, b, c, _] = cell.map(|j| mesh.vertices[j as usize]);
            normals.push(unit(cross(sub(b, a), sub(c, a))));
            for j in 0..arity(cell) {
                let (a, b) = (cell[j], cell[(j + 1) % arity(cell)]);
                if let Some((p, q)) = edges.remove(&(b, a)) {
                    adjacent[i][j] = p;
                    adjacent[p][q] = i;
                } else {
                    edges.insert((a, b), (i, j));
                }
            }
        }
        Self {
            mesh,
            cells,
            normals,
            adjacent,
        }
    }
    fn charts(&self) -> Result<Charts> {
        let mut out = Charts::empty(self.cells.len());
        self.partition(&mut out, vec![true; self.cells.len()])?;
        // Keep simple solids on their original charts. A trial is useful
        // only when there are small patches to reconnect.
        if out.islands.len() > 6 && out.islands.iter().any(|s| s.faces.len() <= 64) {
            let mut joined = Charts::empty(self.cells.len());
            if out.islands.len() >= 12 {
                let mut pending = vec![true; self.cells.len()];
                self.bands(&mut joined, &mut pending);
                if !joined.islands.is_empty() && self.partition(&mut joined, pending).is_err() {
                    return Ok(out);
                }
            }
            if joined.islands.is_empty() {
                joined.faces.clone_from(&out.faces);
                joined.islands.clone_from(&out.islands);
            }
            self.stitch(&mut joined);
            if joined.islands.len() < out.islands.len() {
                joined.original = Some(Box::new(out));
                return Ok(joined);
            }
        }
        Ok(out)
    }
}

impl Surface<'_> {
    fn points(&self, i: usize) -> [Point; 4] {
        self.cells[i].map(|j| self.mesh.vertices[j as usize])
    }

    fn project(&self, patch: &[usize], out: &mut Charts) -> bool {
        let mut sum = [0.; 3];
        for &i in patch {
            let [a, b, c, d] = self.points(i);
            let n = cross(sub(c, a), sub(d, b));
            for j in 0..3 {
                sum[j] += n[j]
            }
        }
        let n = unit(sum);
        if patch.iter().all(|&i| dot(self.normals[i], n) > 0.605) {
            let up = if axis(n) == 2 {
                [0., 1., 0.]
            } else {
                [0., 0., 1.]
            };
            let x = unit(cross(up, n));
            let y = cross(n, x);
            for &i in patch {
                out.faces[i] = self.points(i).map(|p| [dot(p, x), dot(p, y)]);
            }
            if self.accept(patch, out) {
                return true;
            }
        }
        if patch.len() >= 6 {
            for z in [2, 1, 0] {
                if self.wrap(patch, z, out) && self.accept(patch, out) {
                    return true;
                }
            }
        }
        false
    }

    fn center(&self, faces: impl Iterator<Item = usize>) -> Point {
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for i in faces {
            for p in self.points(i) {
                for j in 0..3 {
                    lo[j] = lo[j].min(p[j]);
                    hi[j] = hi[j].max(p[j])
                }
            }
        }
        from_fn(|j| (lo[j] + hi[j]) * 0.5)
    }

    // Cut a closed band along its back. Straight extrusions use the actual
    // distances between rim samples, even when the section is elliptical.
    fn wrap(&self, patch: &[usize], z: usize, out: &mut Charts) -> bool {
        if patch.iter().any(|&i| self.normals[i][z].abs() > 0.93) {
            return false;
        }
        let (x, y) = ((z + 1) % 3, (z + 2) % 3);
        let center = self.center(patch.iter().copied());
        let radial = |p| {
            let d = sub(p, center);
            [d[x], d[y]]
        };
        let mut sign = 0.;
        let mut stations = Vec::new();
        let straight = patch.iter().all(|&i| self.normals[i][z].abs() < 1e-8);
        let mut min = f64::INFINITY;
        let mut max = 0_f64;
        for &i in patch {
            let n = self.normals[i];
            for p in self.points(i) {
                let [u, v] = radial(p);
                let r = (u * u + v * v).sqrt();
                let d = u * n[x] + v * n[y];
                if sign == 0. {
                    sign = d.signum()
                }
                if d * sign <= 0.27 * r {
                    return false;
                }
                min = min.min(r);
                max = max.max(r);
                if straight {
                    stations.push([u, v])
                }
            }
        }
        let angle = |[u, v]: Uv| (-u).atan2(v).rem_euclid(std::f64::consts::TAU);
        // A flared wall loses height in a cylindrical projection.
        // Lean the vertical coordinate toward its mean radial slope.
        let mut slope = [0_f64; 2];
        for &i in patch {
            let v = -self.normals[i][z] * sign;
            slope[0] = slope[0].min(v);
            slope[1] = slope[1].max(v);
        }
        let tilt = if straight {
            0.
        } else {
            (slope[0] + slope[1]) * 0.5
        };
        let mut span = 0.;
        let mut distances = Vec::new();
        if straight {
            stations.sort_unstable_by(|a, b| angle(*a).total_cmp(&angle(*b)));
            stations.dedup();
            for (&a, &b) in stations.iter().zip(stations.iter().cycle().skip(1)) {
                distances.push(span);
                span += ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt();
            }
        } else {
            if max > 2. * min {
                return false;
            }
            span = std::f64::consts::TAU * (min * max).sqrt();
        }
        for &i in patch {
            let mut uv = self.points(i).map(|p| {
                let a = angle(radial(p));
                let s = if straight {
                    let j = stations.partition_point(|&q| angle(q) < a);
                    distances[j]
                } else {
                    a * span / std::f64::consts::TAU
                };
                [s, p[z] + tilt * radial(p)[0].hypot(radial(p)[1])]
            });
            let start = uv.iter().map(|q| q[0]).fold(f64::INFINITY, f64::min);
            for q in &mut uv {
                if q[0] - start > span * 0.5 {
                    q[0] -= span
                }
                q[0] *= sign;
            }
            out.faces[i] = uv;
        }
        // A cut can disconnect a partial band. Give separate islands
        // independent padding instead of sharing one rectangle.
        let mut todo: std::collections::HashSet<_> = patch.iter().copied().collect();
        self.flood(out, &mut todo, patch[0], usize::MAX);
        todo.is_empty()
    }

    // Traverse only welded UV edges. Optionally leave one edge open
    // to see whether it separates a narrow strip into two charts.
    fn flood(
        &self,
        out: &Charts,
        todo: &mut std::collections::HashSet<usize>,
        seed: usize,
        stop: usize,
    ) {
        todo.remove(&seed);
        let mut stack = vec![seed];
        while let Some(i) = stack.pop() {
            for (j, &other) in self.adjacent[i].iter().enumerate() {
                if (i != seed || other != stop)
                    && todo.contains(&other)
                    && out.faces[other].contains(&out.faces[i][j])
                {
                    todo.remove(&other);
                    stack.push(other);
                }
            }
        }
    }
}

impl Surface<'_> {
    fn connected(
        &self,
        seed: usize,
        available: &mut [bool],
        mut cross_edge: impl FnMut(Point, Point) -> bool,
    ) -> Vec<usize> {
        available[seed] = false;
        let mut patch = vec![seed];
        let mut pos = 0;
        while pos < patch.len() {
            let i = patch[pos];
            pos += 1;
            for j in self.adjacent[i] {
                if j != usize::MAX && available[j] && cross_edge(self.normals[i], self.normals[j]) {
                    available[j] = false;
                    patch.push(j);
                }
            }
        }
        patch
    }

    fn partition(&self, out: &mut Charts, mut pending: Vec<bool>) -> Result<()> {
        // Start at hard edges. If a patch folds or stretches too far,
        // partition it by dominant normal and try the connected pieces.
        for split in [false, true] {
            let mut retry = vec![false; self.cells.len()];
            for seed in 0..self.cells.len() {
                if !pending[seed] {
                    continue;
                }
                let patch = self.connected(seed, &mut pending, |a, b| {
                    dot(a, b) > 0.66 && (!split || axis(a) == axis(b))
                });
                if !self.project(&patch, out) {
                    if split {
                        self.divide(&patch, out)?
                    } else {
                        for &i in &patch {
                            retry[i] = true
                        }
                    }
                }
            }
            pending = retry;
        }
        Ok(())
    }

    // A knurled rim turns sharply at the teeth but can still unfold
    // along its perimeter. Leave transverse slots for normal projection.
    fn bands(&self, out: &mut Charts, pending: &mut [bool]) {
        for z in 0..3 {
            let mut wall: Vec<_> = self
                .normals
                .iter()
                .enumerate()
                .map(|(i, n)| pending[i] && n[z].abs() < 1e-8)
                .collect();
            for seed in 0..wall.len() {
                if !wall[seed] {
                    continue;
                }
                let mut turns = 0;
                let mut patch = self.connected(seed, &mut wall, |a, b| {
                    if dot(a, b) <= 0.66 {
                        turns += 1
                    }
                    true
                });
                if turns < 10 {
                    continue;
                }
                let center = self.center(patch.iter().copied());
                patch.retain(|&f| {
                    self.points(f).into_iter().all(|p| {
                        let mut ray = sub(p, center);
                        ray[z] = 0.;
                        dot(ray, self.normals[f]).abs() >= 0.27 * dot(ray, ray).sqrt()
                    })
                });
                if patch.len() >= 12 && self.wrap(&patch, z, out) && self.accept(&patch, out) {
                    for f in patch {
                        pending[f] = false
                    }
                }
            }
        }
    }

    // A normal partition can strand a few faces along a smooth boundary.
    // Try the longest shared edges first. Never cross a hard edge or
    // relax the projection, distortion and self-overlap checks.
    fn stitch(&self, out: &mut Charts) {
        let mut owner = vec![0; self.cells.len()];
        for (id, c) in out.islands.iter().enumerate() {
            for &f in &c.faces {
                owner[f] = id;
            }
        }

        let mut order: Vec<_> = (0..out.islands.len()).collect();
        order.sort_by_key(|&i| out.islands[i].faces.len());
        let mut budget = self.cells.len() * 12;
        for i in order {
            let a = &out.islands[i];
            if a.faces.is_empty() || a.faces.len() > 64 {
                continue;
            }
            let mut borders = std::collections::BTreeMap::new();
            for &f in &a.faces {
                let v = self.points(f);
                for (e, &j) in self.adjacent[f].iter().enumerate() {
                    if j == usize::MAX || owner[j] == i {
                        continue;
                    }
                    let length = borders.entry(owner[j]).or_insert(0_f64);
                    if dot(self.normals[f], self.normals[j]) <= 0.66 {
                        *length = f64::NEG_INFINITY;
                    } else {
                        let d = sub(v[e], v[(e + 1) % arity(self.cells[f])]);
                        *length += dot(d, d).sqrt();
                    }
                }
            }
            let mut near: Vec<_> = borders.into_iter().filter(|p| p.1 > 0.).collect();
            near.sort_by(|a, b| b.1.total_cmp(&a.1));
            for (j, _) in near.into_iter().take(3) {
                let a = &out.islands[i];
                let b = &out.islands[j];
                let n = a.faces.len() + b.faces.len();
                if n > budget || n > 8192 {
                    continue;
                }
                budget -= n;
                let area = |s: Uv| s[0] * s[1];
                let cost = area(a.size) + area(b.size);
                let patch: Vec<_> = b.faces.iter().chain(&a.faces).copied().collect();
                let old: Vec<_> = patch.iter().map(|&f| out.faces[f]).collect();
                if self.project(&patch, out) {
                    let merged = out.islands.pop().unwrap();
                    if area(merged.size) <= cost * 1.1 {
                        for &f in &out.islands[i].faces {
                            owner[f] = j
                        }
                        out.islands[j] = merged;
                        out.islands[i].faces.clear();
                        break;
                    }
                }
                for (f, uv) in patch.into_iter().zip(old) {
                    out.faces[f] = uv
                }
            }
        }
        out.islands.retain(|s| !s.faces.is_empty())
    }

    fn divide(&self, patch: &[usize], out: &mut Charts) -> Result<()> {
        if patch.len() <= 1 {
            return Err("UV projection collapsed a face".into());
        }
        // Separate regions by their surface direction, and keep each
        // component independent so that every cut receives a gutter.
        let mut lo = [1_f64; 3];
        let mut hi = [-1_f64; 3];
        for &i in patch {
            for (j, v) in self.normals[i].into_iter().enumerate() {
                lo[j] = lo[j].min(v);
                hi[j] = hi[j].max(v);
            }
        }
        let k = axis(sub(hi, lo));
        let mid = (hi[k] + lo[k]) * 0.5;
        let mut half = HashMap::new();
        for (j, &i) in patch.iter().enumerate() {
            half.insert(
                i,
                if hi[k] - lo[k] > 1e-6 {
                    self.normals[i][k] > mid
                } else {
                    j >= patch.len() / 2
                },
            );
        }
        for &i in patch {
            let Some(side) = half.remove(&i) else {
                continue;
            };
            let mut part = vec![i];
            let mut at = 0;
            while at < part.len() {
                for j in self.adjacent[part[at]] {
                    if half.get(&j) == Some(&side) {
                        half.remove(&j);
                        part.push(j)
                    }
                }
                at += 1;
            }
            if !self.project(&part, out) {
                self.divide(&part, out)?
            }
        }
        Ok(())
    }

    // Check orientation and the singular values of the map in a local
    // orthonormal triangle frame. Thin input triangles need not be distorted.
    fn accept(&self, patch: &[usize], out: &mut Charts) -> bool {
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        let mut triangles = Vec::with_capacity(patch.len());
        for &i in patch {
            let p = self.points(i);
            let uv = out.faces[i];
            for q in uv {
                for j in 0..2 {
                    lo[j] = lo[j].min(q[j]);
                    hi[j] = hi[j].max(q[j])
                }
            }
            for j in 2..arity(self.cells[i]) {
                let t = [uv[0], uv[j - 1], uv[j]];
                let a = sub(p[j - 1], p[0]);
                let b = sub(p[j], p[0]);
                let n = cross(a, b);
                let area = dot(n, n).sqrt();
                let det = turn(t[0], t[1], t[2]);
                if det <= area * 0.5 || det > area * 1.8 {
                    return false;
                }
                let distortion: f64 = (0..2)
                    .map(|k| {
                        let s = t[1][k] - t[0][k];
                        let v = t[2][k] - t[0][k];
                        let d: Point = from_fn(|m| s * b[m] - v * a[m]);
                        dot(d, d)
                    })
                    .sum();
                if distortion > (1.65 + 1. / 1.65) * area * det {
                    return false;
                }
                triangles.push(t);
            }
        }
        if overlaps(&mut triangles) {
            return false;
        }
        for &i in patch {
            for q in &mut out.faces[i] {
                *q = from_fn(|k| q[k] - lo[k])
            }
        }
        out.islands.push(Island {
            faces: patch.to_vec(),
            size: from_fn(|k| hi[k] - lo[k]),
        });
        true
    }
}

fn turn(a: Uv, b: Uv, c: Uv) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

// Sweep in U and test the six separating axes for candidate pairs.
// If the active set grows too large, let the caller subdivide instead.
fn overlaps(tris: &mut [[Uv; 3]]) -> bool {
    let left = |t: &[Uv; 3]| t[0][0].min(t[1][0]).min(t[2][0]);
    let apart = |a: &[Uv; 3], b: &[Uv; 3]| {
        (0..3).any(|i| b.iter().all(|&q| turn(a[i], a[(i + 1) % 3], q) <= 0.))
    };
    tris.sort_unstable_by(|a, b| left(a).total_cmp(&left(b)));
    let mut budget = tris.len() * 512;
    for (i, a) in tris.iter().enumerate() {
        let right = a[0][0].max(a[1][0]).max(a[2][0]);
        let top = a[0][1].max(a[1][1]).max(a[2][1]);
        let bottom = a[0][1].min(a[1][1]).min(a[2][1]);
        for b in &tris[i + 1..] {
            if left(b) >= right {
                break;
            }
            if budget == 0 {
                return true;
            }
            budget -= 1;
            if b.iter().any(|p| p[1] < top)
                && b.iter().any(|p| p[1] > bottom)
                && !apart(a, b)
                && !apart(b, a)
            {
                return true;
            }
        }
    }
    false
}
