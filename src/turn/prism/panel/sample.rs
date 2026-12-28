mod grid;
use super::*;
use crate::mesh::{Mesh, Resolution, Sampling, MAX_TRIANGLES};

fn pair(a: u32, b: u32) -> (u32, u32) {
    (a.min(b), a.max(b))
}
fn mix(a: Point, b: Point, t: f64) -> Point {
    std::array::from_fn(|i| a[i] + t * (b[i] - a[i]))
}

impl Panel {
    pub(crate) fn mesh(&self, mut q: Resolution) -> Result<Mesh> {
        let body = &self.stock.boundary;
        let mut sag = q
            .adaptive
            .unwrap_or_else(|| self.stock.extent() * (1. - (TAU / (2 * q.radial) as f64).cos()));
        // Preserve split columns on planar walls too. Their upper and lower
        // edges can curve across a junction with another cut.
        for _ in 0..5 {
            if q.adaptive.is_some() {
                q.adaptive = Some(if self.seat.is_some() {
                    sag * 0.495
                } else {
                    sag
                });
                let count = (std::f64::consts::PI * (self.stock.arc_radius() / sag * 1.02).sqrt())
                    .ceil() as usize;
                if count > 512 {
                    return Err("skin chord needs more than 512 circular samples".into());
                }
                q.radial = q.radial.max(count.next_multiple_of(4));
            }
            let scale = self.scale(sag);
            // Every height uses the same subdivision along a common wall.
            // A fan over an unsplit chord can fold on a thin curved inset.
            let regular = self.stock.prisms().is_empty()
                && body.faces.iter().filter(|f| f.cap.is_some()).all(|f| {
                    f.rings.len() == 1
                        && f.rings[0].len() == 4
                        && f.rings[0]
                            .iter()
                            .all(|e| e.angle == 0. && (e.a[0] == e.b[0] || e.a[1] == e.b[1]))
                });
            let spacing = if regular {
                scale.map(|x| x * std::f64::consts::SQRT_2)
            } else {
                scale
            };
            let cost: usize = body
                .faces
                .iter()
                .flat_map(|face| face.rings.iter().flatten())
                .map(|e| e.demand(spacing).ceil().min(MAX_TRIANGLES as f64) as usize)
                .sum();
            if cost > MAX_TRIANGLES / 2 {
                return Err("skin boundary exceeds triangle limit".into());
            }
            let mut mesh = body.sample_faces(
                q,
                false,
                q.adaptive.map(|_| Sampling::Assembly),
                false,
                Some(super::super::cap::Alignment::Panel(self, spacing, regular)),
                body.faces
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| self.seat.is_none_or(|(floor, _, _)| *i != floor))
                    .map(|(_, f)| (f, &f.rings)),
            )?;
            if !regular && !self.grid.is_empty() {
                let start = mesh.vertices.len();
                grid::lattice(&mut mesh, scale, self);
                let seeded = mesh.vertices.len() != start;
                self.refine(&mut mesh, scale, seeded)?;
                if seeded {
                    grid::rows(&mut mesh);
                }
            }
            if let Some((_, c, r)) = self.seat {
                hemisphere(&mut mesh, c, r)?;
            }
            for v in &mut mesh.vertices {
                *v = self.at(*v);
            }
            if q.adaptive.is_none() || (mesh.volume() / self.volume - 1.).abs() <= 0.0049 {
                return Ok(mesh);
            }
            sag *= 0.5;
        }
        Err("panel mesh volume failed to converge".into())
    }

    // All four corners in the same half-unit disk satisfy the same
    // Hessian bound as refine(), whichever diagonal a reader chooses.
    // Work on one height chart only, never across a wall or a step.
    pub(crate) fn cell_check(&self, sag: f64) -> impl Fn([Point; 4]) -> bool + '_ {
        let scale = self.scale(sag);
        move |p| {
            if self.grid.is_empty() {
                return false;
            }
            let [x, y] = [0, 1].map(|i| p.iter().map(|v| v[i]).sum::<f64>() / 4.);
            let base = p[0][2] - self.value(xy(p[0]), false);
            self.follows(base)
                && p.iter().all(|&v| {
                    ((v[0] - x) * scale[0]).powi(2) + ((v[1] - y) * scale[1]).powi(2) <= 0.25
                        && (v[2] - base - self.value(xy(v), false)).abs() < 1e-9
                })
        }
    }

    // Bound the Hessian by the convex hull of the Bezier differences.
    // Normalize XY so a triangle inside a disk of diameter one meets
    // the chord target. The weighted Taylor remainder is at most
    // half the Hessian bound times that disk's squared radius.
    fn scale(&self, sag: f64) -> V {
        if self.grid.is_empty() {
            return [0.; 2];
        }
        let g = &self.grid;
        let [lo, hi] = self.limits();
        let [n, m] = [(g[0].len() - 1) as f64, (g.len() - 1) as f64];
        let [dx, dy] = [hi[0] - lo[0], hi[1] - lo[1]];
        let [mut xx, mut yy, mut xy] = [0_f64; 3];
        for (i, row) in g.iter().enumerate() {
            for (j, &[_, _, a]) in row.iter().enumerate() {
                if j >= 2 {
                    xx = xx.max((a - 2. * row[j - 1][2] + row[j - 2][2]).abs())
                }
                if i >= 2 {
                    yy = yy.max((a - 2. * g[i - 1][j][2] + g[i - 2][j][2]).abs())
                }
                if i > 0 && j > 0 {
                    xy = xy.max((a - g[i - 1][j][2] - row[j - 1][2] + g[i - 1][j - 1][2]).abs())
                }
            }
        }
        // Bound the mixed term with 2 |dx dy| <= dx² + dy².
        let k = xy * n * m / (dx * dy);
        [
            xx * n * (n - 1.) / dx.powi(2),
            yy * m * (m - 1.) / dy.powi(2),
        ]
        .map(|q| ((q + k) / (8. * sag)).sqrt())
    }

    // Split one edge for both incident triangles. This keeps cut contours
    // attached to their vertical walls and avoids refining flat floors.
    fn refine(&self, m: &mut Mesh, scale: V, seeded: bool) -> Result<()> {
        // On a surface curved mainly in one direction, swapping a diagonal
        // for a better aspect ratio can introduce another overlong edge.
        // Finish stubborn regions by bisection alone, at the same tolerance.
        const ORDER_PASSES: usize = 14;
        for pass in 0..ORDER_PASSES + 6 {
            let point = |id: u32| xy(m.vertices[id as usize]);
            let cap_side = |ids: &[u32; 3]| {
                let [a, b, c] = ids.map(|i| m.vertices[i as usize]);
                if a[2] != b[2] || a[2] != c[2] || !self.follows(a[2]) {
                    return None;
                }
                Some(cross(sub(xy(b), xy(a)), sub(xy(c), xy(a))) > 0.)
            };
            if pass < ORDER_PASSES {
                m.faces.sort_by_key(&cap_side);
                for group in m.faces.chunk_by_mut(|a, b| cap_side(a) == cap_side(b)) {
                    if let Some(up) = cap_side(&group[0]) {
                        cap::order(
                            group,
                            |i| {
                                let [x, y] = point(i);
                                let floor = scale[0].max(scale[1]) * 0.25;
                                if floor == 0. {
                                    [x, y]
                                } else {
                                    [x * scale[0].max(floor), y * scale[1].max(floor)]
                                }
                            },
                            up,
                            seeded,
                        )
                    }
                }
            }
            let mut splits = BTreeMap::new();
            for &[a, b, c] in &m.faces {
                if cap_side(&[a, b, c]).is_none() {
                    continue;
                }
                // Only bisect the longest edge. The new edge may remove
                // the need to split the other two after local reordering.
                let d = |i, j| {
                    let [x, y] = sub(point(i), point(j));
                    [x * scale[0], y * scale[1]]
                };
                let sides = [(a, b), (b, c), (c, a)];
                let v = sides.map(|(i, j)| d(i, j));
                let l = v.map(|u| dot(u, u));
                let k = (0..3).max_by(|&i, &j| l[i].total_cmp(&l[j])).unwrap();
                // An obtuse triangle fits inside its longest diameter.
                // For an acute triangle also bound the circumdiameter.
                let acute = 2. * l[k] < l.iter().sum();
                if l[k] > 1. + 1e-9
                    || (acute && l[0] * l[1] * l[2] > cross(v[0], v[1]).powi(2) * (1. + 1e-9))
                {
                    splits.insert(pair(sides[k].0, sides[k].1), 0);
                }
            }
            for (&(a, b), id) in &mut splits {
                *id = m.vertices.len() as u32;
                m.vertices
                    .push(mix(m.vertices[a as usize], m.vertices[b as usize], 0.5));
            }
            if splits.is_empty() {
                return Ok(());
            }
            if m.faces.len() + 2 * splits.len() > MAX_TRIANGLES {
                return Err("skin exceeds triangle limit".into());
            }
            // One, two or three split sides. Rotate to the same local case.
            for [a, b, c] in std::mem::take(&mut m.faces) {
                let [i, j, k] =
                    [pair(a, b), pair(b, c), pair(c, a)].map(|q| splits.get(&q).copied());
                match (i, j, k) {
                    (None, None, None) => m.faces.push([a, b, c]),
                    (Some(x), Some(y), Some(z)) => {
                        m.faces.extend([[a, x, z], [x, b, y], [z, y, c], [x, y, z]])
                    }
                    _ => {
                        for (a, b, c, x, y, z) in
                            [(a, b, c, i, j, k), (b, c, a, j, k, i), (c, a, b, k, i, j)]
                        {
                            if let (Some(x), None) = (x, z) {
                                m.faces.push([a, x, c]);
                                if let Some(y) = y {
                                    m.faces.extend([[x, b, y], [x, y, c]]);
                                } else {
                                    m.faces.push([x, b, c]);
                                }
                                break;
                            }
                        }
                    }
                }
            }
        }
        Err("skin needs finer starting sections or a coarser tolerance".into())
    }
}

fn hemisphere(m: &mut Mesh, center: Point, r: f64) -> Result<()> {
    let mut ring: Vec<_> = m
        .vertices
        .iter()
        .enumerate()
        .filter(|(_, p)| {
            (p[2] - center[2]).abs() < EPS && (norm(sub(xy(**p), xy(center))) - r).abs() < EPS
        })
        .map(|(i, _)| i as u32)
        .collect();
    let angle = |i: u32| {
        let [x, y] = sub(xy(m.vertices[i as usize]), xy(center));
        y.atan2(x)
    };
    ring.sort_by(|&i, &j| angle(i).total_cmp(&angle(j)));
    let n = ring.len();
    if !(8..=1024).contains(&n) {
        return Err("unsupported bowl rim sampling".into());
    }
    // Uniform angles all the way to the pole waste vertices and make
    // slivers. Shorten the parallels while keeping the four meridians.
    let start = angle(ring[0]);
    let steps = n.div_ceil(4);
    let intervals = |ids: &[u32]| {
        let mut row = ids
            .iter()
            .map(|&i| {
                let p = m.vertices[i as usize];
                let a = (p[1] - center[1]).atan2(p[0] - center[0]);
                (i, (a - start + 1e-9).rem_euclid(TAU))
            })
            .collect::<Vec<_>>();
        row.push((ids[0], TAU));
        for i in 0..ids.len() {
            row[i].1 = (row[i].1 + row[i + 1].1) * 0.5;
        }
        row
    };
    let mut prev = intervals(&ring);
    for j in 1..steps {
        let (s, c) = (TAU * 0.25 * j as f64 / steps as f64).sin_cos();
        let count = ((n as f64 * c).ceil() as usize).next_multiple_of(4);
        let mut row = Vec::with_capacity(count + 1);
        let pitch = TAU / count as f64;
        for i in 0..count {
            let t = i as f64 * pitch;
            let (y, x) = (start + t).sin_cos();
            row.push((m.vertices.len() as u32, t + pitch * 0.5));
            m.vertices.push([
                center[0] + r * c * x,
                center[1] + r * c * y,
                center[2] - r * s,
            ]);
        }
        row.push((row[0].0, TAU));
        crate::turn::preview::zipper(m, &prev, &row, false);
        prev = row;
    }
    let pole = m.vertices.len() as u32;
    m.vertices.push([center[0], center[1], center[2] - r]);
    for edge in prev.windows(2) {
        m.faces.push([edge[0].0, edge[1].0, pole]);
    }
    Ok(())
}
