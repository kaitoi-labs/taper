//! Trade redundant samples on flat faces for a row halfway down each
//! opening. This leaves the chords of the cut and all outer edges intact.
use super::*;
use std::ops::Range;

#[derive(Default)]
pub(super) struct Rows {
    pub uv: Vec<Uv>,
    pub faces: Vec<[u32; 3]>,
    pub cuts: BTreeMap<(u32, u32), Vec<u32>>,
    shift: Vec<(u32, Uv)>,
    rings: Vec<Range<u32>>,
}

const MIN_ANGLE: f64 = 10_f64.to_radians();

impl Rows {
    pub fn add(
        &mut self,
        b: &Band,
        path: &[(Uv, Option<u32>)],
        scale: Uv,
        thickness: f64,
        grid: &[Uv],
    ) -> bool {
        let rim = path.iter().map(|(p, _)| b.uv(*p, 1.));
        // A single new row must be necessary and sufficient. Check both
        // aspect extremes, since an edit can leave one long rim edge.
        let slope = MIN_ANGLE.tan();
        let mut needed = false;
        for (a, b) in rim.clone().zip(rim.clone().cycle().skip(1)) {
            let [x, y]: Uv = from_fn(|k| (a[k] - b[k]) * scale[k]);
            let length = (x * x + y * y).sqrt();
            if length < 0.5 * thickness * slope || length * slope > 0.5 * thickness {
                return false;
            }
            needed |= length < thickness * slope;
        }
        if !needed {
            return false;
        }
        if self.uv.is_empty() {
            self.uv.extend_from_slice(grid);
        }
        let first = self.uv.len() as u32;
        self.uv.extend(rim);
        self.rings.push(first..self.uv.len() as u32);
        // Match two rim chords to one frame edge where their pitches agree.
        let edge = |k: usize| first + (k % path.len()) as u32;
        let mut left = 0;
        for right in 1..=path.len() {
            let Some(end) = path[right % path.len()].1 else {
                continue;
            };
            let Some(start) = path[left].1 else {
                return false;
            };
            let mut prev = start;
            let mut run = vec![];
            // Preserve grid intersections and isolated long intervals
            // introduced by an edit in another row.
            let length = |k: usize| {
                let (a, b) = (path[k].0, path[(k + 1) % path.len()].0);
                (a[0] - b[0]).abs() + (a[1] - b[1]).abs()
            };
            let pitch = (left..right).map(length).fold(f64::INFINITY, f64::min);
            let mut i = left;
            while i < right {
                let pair = i + 1 < right && length(i).max(length(i + 1)) <= 1.5 * pitch;
                let j = i + 1 + usize::from(pair);
                let next = if j == right {
                    end
                } else {
                    let id = self.uv.len() as u32;
                    self.uv.push(path[j].0);
                    run.push(id);
                    id
                };
                self.shift.push((prev, shoulder(b, path[i].0)));
                // A short end run at a corner has only one frame edge. Fan
                // from the inboard end so the corner chord gets a shorter diagonal.
                let corner = |k: usize| {
                    (0..2).all(|s| {
                        let v = path[k % path.len()].0[s];
                        v == b.lo[s] || v == b.hi[s]
                    })
                };
                if pair && right - left == 2 && corner(j) {
                    triangle(&mut self.faces, edge(i + 1), edge(i), prev);
                    skins(&mut self.faces, [prev, next, edge(j), edge(i + 1)]);
                } else if pair && right - left == 2 && corner(i) {
                    skins(&mut self.faces, [edge(i), prev, next, edge(i + 1)]);
                    triangle(&mut self.faces, edge(i + 1), next, edge(j));
                } else if pair {
                    step(
                        &mut self.faces,
                        [edge(i), edge(i + 1), edge(j)],
                        [prev, next],
                        false,
                    );
                } else {
                    skins(&mut self.faces, [prev, next, edge(j), edge(i)]);
                }
                prev = next;
                i = j;
            }
            if !run.is_empty() {
                run.reverse();
                self.cuts.insert((end, start), run);
            }
            left = right;
        }
        true
    }

    pub fn finish(mut self, scale: Uv, limit: usize, plain: Vec<[u32; 4]>) -> Option<Self> {
        margins(plain, &mut self.uv, &mut self.faces, scale);
        let n: usize = self.rings.iter().map(Range::len).sum();
        if self.faces.len() + 4 * n > limit {
            return None;
        }
        for (i, p) in self.shift.drain(..) {
            self.uv[i as usize] = p;
        }
        // Flat, orthogonal control grids let us check both skins
        // in physical units without sampling the surface again.
        let edge = |a: u32, b: u32| -> Uv {
            from_fn(|s| scale[s] * (self.uv[(b / 2) as usize][s] - self.uv[(a / 2) as usize][s]))
        };
        let area = |i, j, k| cross2(edge(i, j), edge(j, k)) * if i % 2 == 0 { 1. } else { -1. };
        let squared = |i, j| {
            let [x, y] = edge(i, j);
            x * x + y * y
        };
        let threshold = MIN_ANGLE.sin().powi(2);
        // Faces come in pairs: a quad, or a triangle on each skin.
        for pair in self.faces.as_chunks::<2>().0 {
            let [[a, b, c], [d, e, f]] = *pair;
            // Reject a concave quad even if its chosen diagonal is valid.
            if a == d && c == e && a % 2 == c % 2 && (area(b, c, f) <= 0. || area(f, a, b) <= 0.) {
                return None;
            }
            for &[i, j, k] in pair {
                // Outer walls use the original boundary.
                if i % 2 != j % 2 || i % 2 != k % 2 {
                    continue;
                }
                let h = area(i, j, k);
                let (x, y, z) = (squared(i, j), squared(j, k), squared(k, i));
                if h <= 0. || h * h < threshold * (x * y).max(z * x.max(y)) {
                    return None;
                }
            }
        }
        Some(self)
    }

    pub fn mesh(self, point: impl Fn(Uv) -> [Point; 2]) -> Mesh {
        let mut mesh = Mesh {
            vertices: self.uv.into_iter().flat_map(point).collect(),
            faces: self.faces,
        };
        for ring in self.rings {
            let start = mesh.vertices.len() as u32;
            let n = ring.len() as u32;
            for i in 0..n {
                let j = (i + 1) % n;
                let a = 2 * (ring.start + i);
                let b = 2 * (ring.start + j);
                let p = start + i;
                let q = start + j;
                mesh.vertices.push(mix(
                    mesh.vertices[a as usize],
                    mesh.vertices[a as usize + 1],
                    0.5,
                ));
                quad(&mut mesh.faces, [a, b, q, p]);
                quad(&mut mesh.faces, [p, q, b + 1, a + 1]);
            }
        }
        crate::sweep::compact(&mut mesh);
        mesh
    }
}

// Bow the rectangular frame toward the rounded rim. Keep full depth at
// the middle of each side and pull the corners in by one sixth.
fn shoulder(b: &Band, p: Uv) -> Uv {
    let u: Uv = from_fn(|i| {
        let side = if p[i] > b.center[i] { b.hi[i] } else { b.lo[i] };
        (p[i] - b.center[i]) / (side - b.center[i])
    });
    from_fn(|i| {
        let t = u[1 - i];
        let weight = if u[i] > 1. - 1e-10 {
            1. - t * t / 6.
        } else {
            0.8
        };
        b.center[i] + weight * (p[i] - b.center[i])
    })
}

// A thin outer cell can share a midpoint with its neighbor. Split both
// cells together so the shared edge never contains a hanging vertex.
fn margins(plain: Vec<[u32; 4]>, uv: &mut Vec<Uv>, faces: &mut Vec<[u32; 3]>, scale: Uv) {
    let slope = MIN_ANGLE.tan();
    let mut done = vec![false; plain.len()];
    for (i, q) in plain.iter().enumerate() {
        if done[i] {
            continue;
        }
        for k in 0..4 {
            let [a, b, c, d] = from_fn(|j| q[(j + k) % 4]);
            let len = |x: u32, y: u32| {
                (0..2)
                    .map(|p| scale[p] * (uv[x as usize][p] - uv[y as usize][p]).abs())
                    .sum::<f64>()
            };
            if len(a, b) * slope <= len(b, c) {
                continue;
            }
            // Unwrapped cells are sorted by their lower left grid index.
            // The step from c to b crosses edge ab into the next cell.
            let Some(base) = (q[0] + b).checked_sub(c) else {
                continue;
            };
            if let Ok(j) = plain.binary_search_by_key(&base, |r| r[0]) {
                if done[j] {
                    continue;
                }
                let m = uv.len() as u32;
                uv.push(mid(uv[a as usize], uv[b as usize]));
                step(faces, [a, m, b], [d, c], true);
                step(faces, [b, m, a], [plain[j][(k + 1) % 4], plain[j][k]], true);
                done[i] = true;
                done[j] = true;
                break;
            }
        }
    }
    for (i, q) in plain.into_iter().enumerate() {
        if !done[i] {
            // Use one diagonal direction across neighboring flat cells.
            let [a, b, c, d] = q;
            skins(faces, [b, c, d, a]);
        }
    }
}
