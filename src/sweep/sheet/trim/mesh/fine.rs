//! Trade redundant samples on flat faces for rows inside each
//! opening. This leaves the chords of the cut and the outer silhouette intact.
use super::*;

// One interior point at a fraction of the thickness, or three at quarters.
// The same column belongs to the two wall faces meeting at a rim vertex.
#[derive(Clone, Copy)]
enum Split {
    One(f64),
    Quarters,
}

struct Wall {
    first: u32,
    splits: Vec<Split>,
}

#[derive(Default)]
pub(super) struct Rows {
    pub uv: Vec<Uv>,
    pub faces: Vec<[u32; 3]>,
    pub cuts: BTreeMap<(u32, u32), Vec<u32>>,
    shift: Vec<(u32, Uv)>,
    walls: Vec<Wall>,
    staggered: bool,
}

const MIN_ANGLE: f64 = 10_f64.to_radians();
// Leave extra clearance for the shorter chords when writing f32 positions.
const DENSE_ANGLE: f64 = 10.1_f64.to_radians();

fn distance(a: Uv, b: Uv, scale: Uv) -> f64 {
    let [x, y]: Uv = from_fn(|k| (a[k] - b[k]) * scale[k]);
    (x * x + y * y).sqrt()
}

fn wall_splits(
    rim: impl Iterator<Item = Uv> + Clone,
    n: usize,
    scale: Uv,
    thickness: f64,
) -> Option<(Vec<Split>, bool)> {
    let slope = MIN_ANGLE.tan();
    let widths = rim
        .clone()
        .zip(rim.clone().cycle().skip(1))
        .map(|(a, b)| distance(a, b, scale));
    let (mut shortest, mut longest) = (f64::INFINITY, 0_f64);
    for w in widths.clone() {
        shortest = shortest.min(w);
        longest = longest.max(w);
    }
    if longest * slope > 0.5 * thickness {
        return None;
    }
    // A neighboring opening can need extra rows even when this one
    // already clears the angle target with a single wall quad.
    if shortest >= thickness * slope {
        return Some((vec![], false));
    }
    let dense = shortest < 0.5 * thickness * slope;
    let splits = if dense {
        // The nearest split must be within width / tan(min angle) of
        // each skin. Alternate its side around the closed rim.
        if !n.is_multiple_of(2)
            || shortest < 0.25 * thickness * DENSE_ANGLE.tan()
            || longest > 0.25 * thickness
        {
            return None;
        }
        let mut prev = widths.clone().last()?;
        widths
            .enumerate()
            .map(|(i, w)| {
                let pitch = w.min(prev) / thickness;
                prev = w;
                let reach = (pitch / (DENSE_ANGLE.tan())).min(0.5);
                // Limit the skew between neighbors. Subdivide only the
                // columns where a single point would slant too far.
                if 1. - 2. * reach > 3.5 * pitch {
                    Split::Quarters
                } else if i % 2 == 0 {
                    Split::One(reach)
                } else {
                    Split::One(1. - reach)
                }
            })
            .collect()
    } else {
        vec![Split::One(0.5); n]
    };

    Some((splits, dense))
}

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
        let Some((splits, dense)) = wall_splits(rim.clone(), path.len(), scale, thickness) else {
            return false;
        };
        self.staggered |= dense;
        if self.uv.is_empty() {
            self.uv.extend_from_slice(grid);
        }
        let first = self.uv.len() as u32;
        self.uv.extend(rim);
        let edge = |k: usize| first + (k % path.len()) as u32;
        let split = !splits.is_empty();
        if split {
            self.walls.push(Wall { first, splits });
        } else {
            for i in 0..path.len() {
                let (a, b) = (2 * edge(i), 2 * edge(i + 1));
                quad(&mut self.faces, [a, b, b + 1, a + 1]);
            }
        }
        // For shorter chords insert an inner loop at the same stations as
        // the frame. Both loops use four pitches, including across an edit.
        let inner = |i, uv: &mut Vec<Uv>| {
            let p = uv[edge(i) as usize];
            let id = uv.len() as u32;
            // Keep this row close to the rim on the short side of an edit.
            let len = |q| distance(p, q, scale);
            let pitch =
                len(uv[edge(i + 1) as usize]).min(len(uv[edge(i + path.len() - 1) as usize]));
            let offset = 0.15_f64.min(3.75 * pitch / len(b.center));
            uv.push(from_fn(|k| p[k] + offset * (p[k] - b.center[k])));
            id
        };
        let start_inner = if dense { inner(0, &mut self.uv) } else { 0 };
        let mut inside = start_inner;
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
                // Trade a frame station for a wall split only on this rim.
                // Compare adjacent intervals locally, so consecutive long
                // ones can pair without absorbing an isolated short edge.
                let pair = split && i + 1 < right && {
                    let (a, b) = (length(i), length(i + 1));
                    a.max(b) <= 1.5 * a.min(b)
                };
                let mut j = i + 1;
                if dense {
                    let mut span = length(i);
                    while j < right && span + length(j) <= 4. * pitch * (1. + 1e-8) {
                        span += length(j);
                        j += 1;
                    }
                } else if pair {
                    j += 1;
                }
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
                if dense {
                    let q = if j == path.len() {
                        start_inner
                    } else {
                        inner(j, &mut self.uv)
                    };
                    skins(&mut self.faces, [prev, next, q, inside]);
                    // The middle chord pairs with the inner loop. Split the
                    // remaining triangles evenly between its endpoints.
                    let m = i + (j - i - 1) / 2;
                    for k in i..m {
                        triangle(&mut self.faces, edge(k + 1), edge(k), inside);
                    }
                    skins(&mut self.faces, [inside, q, edge(m + 1), edge(m)]);
                    for k in m + 1..j {
                        triangle(&mut self.faces, edge(k + 1), edge(k), q);
                    }
                    inside = q;
                } else if pair && right - left == 2 && corner(j) {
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

    pub fn plain(uv: Vec<Uv>, faces: Vec<[u32; 3]>) -> Self {
        Self {
            uv,
            faces,
            ..Self::default()
        }
    }

    // Along a straight border two cells can share the same length more
    // evenly. Slide only along that border. On a pair of plain skin cells
    // move the other end too, just enough to clear the angle target.
    pub fn balance(
        &mut self,
        axes: &[Vec<f64>; 2],
        scale: Uv,
        thickness: f64,
        cuts: &BTreeMap<(u32, u32), Vec<u32>>,
    ) {
        let mut moved = vec![];
        let slope = MIN_ANGLE.tan();
        let long = thickness / slope;
        let row = axes[0].len();
        for k in 0..2 {
            let axis = &axes[k];
            let other = &axes[1 - k];
            let stride = if k == 0 { 1 } else { row };
            for (edge, inside) in [(0, 1), (other.len() - 1, other.len() - 2)] {
                let index = |i, j| i * stride + j * (row / stride);
                let depth = (other[edge] - other[inside]).abs() * scale[1 - k];

                for (i, v) in axis.windows(3).enumerate() {
                    let [a, b] = [0, 1].map(|j| (v[j + 1] - v[j]) * scale[k]);
                    let mid = index(i + 1, edge);
                    let inner = index(i + 1, inside);
                    let shift = if a.max(b) > long && (a + b) * 0.5 <= long {
                        (b - a) * 0.5
                    } else if self.walls.is_empty() && a.min(b) < depth * slope {
                        let width = depth.max(thickness) * DENSE_ANGLE.tan();
                        if a + b < 2. * width
                            || [i, i + 2].iter().any(|&x| {
                                let t = index(x, inside) as u32;
                                cuts.contains_key(&(inner as u32, t))
                                    || cuts.contains_key(&(t, inner as u32))
                            })
                        {
                            continue;
                        }
                        let delta = if a < b { width - a } else { b - width };
                        moved.push((inner, k, self.uv[inner][k]));
                        self.uv[inner][k] += delta / scale[k];
                        delta
                    } else {
                        continue;
                    };
                    moved.push((mid, k, self.uv[mid][k]));
                    self.uv[mid][k] += shift / scale[k];
                }
            }
        }
        if moved.is_empty() {
            return;
        }
        let mut swaps = vec![];
        // Check both neighbors again in case two proposed moves overlap.
        let walls_ok = moved.iter().all(|&(i, k, _)| {
            let step = if k == 0 { 1 } else { row };
            [i - step, i].iter().all(|&j| {
                let span = (self.uv[j + step][k] - self.uv[j][k]) * scale[k];
                (thickness * slope..=long).contains(&span)
            })
        });
        if !walls_ok || self.minimum(scale, Some(&mut swaps)).is_none() {
            for (i, k, p) in moved.into_iter().rev() {
                self.uv[i][k] = p;
            }
        } else {
            // Swap only the diagonals needed to clear the angle target.
            for i in swaps {
                let [[a, b, c], [_, _, d]] = self.faces.as_chunks::<2>().0[i];
                self.faces[2 * i] = [b, c, d];
                self.faces[2 * i + 1] = [b, d, a];
            }
        }
    }

    pub fn finish(
        mut self,
        scale: Uv,
        limit: usize,
        plain: Vec<[u32; 4]>,
        mut adjust: Vec<(u32, Uv)>,
    ) -> Option<Self> {
        if self.walls.is_empty() {
            return None;
        }
        margins(plain, &mut self.uv, &mut self.faces, scale);
        // Each interval is incident to one triangle on either side of
        // the column, including where the two split counts differ.
        let walls: usize = self
            .walls
            .iter()
            .flat_map(|w| &w.splits)
            .map(|s| match s {
                Split::One(_) => 4,
                Split::Quarters => 8,
            })
            .sum();
        if self.faces.len() + walls > limit {
            return None;
        }
        for (i, p) in self.shift.drain(..) {
            self.uv[i as usize] = p;
        }
        // Keep the last valid layout unless the alternative preserves
        // winding, convexity and the tightest triangle on either skin.
        let minimum = self.minimum(scale, None)?;
        if !adjust.is_empty() {
            let mut exchange = |uv: &mut [Uv]| {
                for (i, p) in &mut adjust {
                    std::mem::swap(&mut uv[*i as usize], p);
                }
            };
            exchange(&mut self.uv);
            if self.minimum(scale, None).is_none_or(|m| m < minimum) {
                exchange(&mut self.uv);
            }
        }
        Some(self)
    }

    // Smallest squared sine from the two longest sides of each triangle.
    fn minimum(&self, scale: Uv, mut swaps: Option<&mut Vec<usize>>) -> Option<f64> {
        let mut minimum = 1_f64;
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
        let threshold = if self.staggered {
            DENSE_ANGLE
        } else {
            MIN_ANGLE
        }
        .sin()
        .powi(2);
        let sine_squared = |[i, j, k]: [u32; 3]| {
            let h = area(i, j, k);
            let (x, y, z) = (squared(i, j), squared(j, k), squared(k, i));
            let sides = (x * y).max(z * x.max(y));
            if h <= 0. || h * h < threshold * sides {
                None
            } else {
                Some(h * h / sides)
            }
        };
        // Faces come in pairs: a quad, or a triangle on each skin.
        for (index, &[p, q]) in self.faces.as_chunks::<2>().0.iter().enumerate() {
            let [a, b, c] = p;
            let [d, e, f] = q;
            if a % 2 != b % 2 || a % 2 != c % 2 {
                continue;
            }
            let cell = a == d && c == e;
            // A good diagonal alone does not establish convexity.
            if cell && (area(b, c, f) <= 0. || area(f, a, b) <= 0.) {
                return None;
            }
            if let (Some(x), Some(y)) = (sine_squared(p), sine_squared(q)) {
                minimum = minimum.min(x).min(y);
            } else if cell {
                minimum = minimum
                    .min(sine_squared([b, c, f])?)
                    .min(sine_squared([b, f, a])?);
                swaps.as_mut()?.push(index);
            } else {
                return None;
            }
        }
        Some(minimum)
    }

    pub fn mesh(self, point: impl Fn(Uv) -> [Point; 2]) -> Mesh {
        let mut mesh = Mesh {
            vertices: self.uv.into_iter().flat_map(point).collect(),
            faces: self.faces,
        };
        for wall in self.walls {
            let first = mesh.vertices.len() as u32;
            let mut p = first;
            for (i, (&left, &right)) in wall
                .splits
                .iter()
                .zip(wall.splits.iter().cycle().skip(1))
                .enumerate()
            {
                let a = 2 * (wall.first + i as u32);
                let b = 2 * (wall.first + ((i + 1) % wall.splits.len()) as u32);
                let at = |h| mix(mesh.vertices[a as usize], mesh.vertices[a as usize + 1], h);
                match left {
                    Split::One(h) => mesh.vertices.push(at(h)),
                    Split::Quarters => mesh.vertices.extend([0.25, 0.5, 0.75].map(at)),
                }
                let q = if b < a {
                    first
                } else {
                    mesh.vertices.len() as u32
                };
                let f = &mut mesh.faces;
                // In both halves the diagonal goes to the nearer split.
                match (left, right) {
                    (Split::One(h), Split::One(k)) if h < k => {
                        quad(f, [b, q, p, a]);
                        quad(f, [q, b + 1, a + 1, p]);
                    }
                    (Split::One(_), Split::One(_)) => {
                        quad(f, [a, b, q, p]);
                        quad(f, [p, q, b + 1, a + 1]);
                    }
                    (Split::Quarters, Split::Quarters) => {
                        quad(f, [a, b, q, p]);
                        quad(f, [p, q, q + 1, p + 1]);
                        quad(f, [p + 1, q + 1, q + 2, p + 2]);
                        quad(f, [p + 2, q + 2, b + 1, a + 1]);
                    }
                    (Split::Quarters, _) => transition(f, [a, p], [b, q], false),
                    (_, Split::Quarters) => transition(f, [b, q], [a, p], true),
                }
                p = q;
            }
        }
        crate::sweep::compact(&mut mesh);
        mesh
    }
}

// Join four intervals to two. Keep the end triangles separate so that
// the OBJ writer cannot combine a turn into a stretched quad.
fn transition(f: &mut Vec<[u32; 3]>, [a, p]: [u32; 2], [b, q]: [u32; 2], reverse: bool) {
    let mut tri = |x, y, z| f.push(if reverse { [x, z, y] } else { [x, y, z] });
    tri(b, p, a);
    tri(p + 2, b + 1, a + 1);
    for pair in [b, p, p + 1, p + 2, b + 1].windows(2) {
        tri(pair[1], pair[0], q);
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
