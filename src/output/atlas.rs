//! Per-corner texture coordinates for optional mesh exports. Work on the
//! original connectivity, before splitting smooth vertices for the renderer.
use super::*;
use std::{array::from_fn, collections::HashMap};

mod pack;

type Uv = [f64; 2];
type Polygon = [u32; 4];
pub(super) type Corners = [[f32; 2]; 4];

struct Island {
    faces: Vec<usize>,
    size: Uv,
}

pub(super) struct Charts {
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

impl Charts {
    pub(super) fn new(mesh: &Mesh, cells: &[Polygon]) -> Result<Self> {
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
        let surface = Surface {
            mesh,
            cells,
            normals,
            adjacent,
        };
        let mut out = Self {
            faces: vec![[[0.; 2]; 4]; cells.len()],
            islands: vec![],
        };
        // Start at hard edges. If a patch folds or stretches too far,
        // partition it by dominant normal and try the connected pieces.
        let mut pending = vec![true; cells.len()];
        for split in [false, true] {
            let mut retry = vec![false; cells.len()];
            for seed in 0..cells.len() {
                if !pending[seed] {
                    continue;
                }
                pending[seed] = false;
                let mut patch = vec![seed];
                let mut pos = 0;
                while pos < patch.len() {
                    let i = patch[pos];
                    pos += 1;
                    for j in surface.adjacent[i] {
                        if j == usize::MAX || !pending[j] {
                            continue;
                        }
                        let (a, b) = (surface.normals[i], surface.normals[j]);
                        if dot(a, b) > 0.66 && (!split || axis(a) == axis(b)) {
                            pending[j] = false;
                            patch.push(j);
                        }
                    }
                }
                if !surface.project(&patch, &mut out) {
                    if split {
                        surface.divide(&patch, &mut out)?
                    } else {
                        for &i in &patch {
                            retry[i] = true
                        }
                    }
                }
            }
            pending = retry;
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

    // Cut a closed band along its back. Straight extrusions use the actual
    // distances between rim samples, even when the section is elliptical.
    fn wrap(&self, patch: &[usize], z: usize, out: &mut Charts) -> bool {
        if patch.iter().any(|&i| self.normals[i][z].abs() > 0.93) {
            return false;
        }
        let (x, y) = ((z + 1) % 3, (z + 2) % 3);
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for &i in patch {
            for p in self.points(i) {
                for j in 0..3 {
                    lo[j] = lo[j].min(p[j]);
                    hi[j] = hi[j].max(p[j])
                }
            }
        }
        let center = from_fn(|j| (lo[j] + hi[j]) * 0.5);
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
        todo.remove(&patch[0]);
        let mut stack = vec![patch[0]];
        while let Some(i) = stack.pop() {
            for (j, &other) in self.adjacent[i].iter().enumerate() {
                if todo.contains(&other) && out.faces[other].contains(&out.faces[i][j]) {
                    todo.remove(&other);
                    stack.push(other);
                }
            }
        }
        todo.is_empty()
    }
}

impl Surface<'_> {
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

pub(super) use pack::pack;
