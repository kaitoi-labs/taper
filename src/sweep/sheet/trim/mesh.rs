//! Replace a rectangle of the regular grid by nested trim loops. Only
//! cells immediately outside the rectangle receive transition triangles.
use super::*;
use crate::mesh::{QUAD_COSINE, QUAD_WARP};
use std::{array::from_fn, collections::BTreeMap};

mod fine;
mod strips;

fn quad(f: &mut Vec<[u32; 3]>, [a, b, c, d]: [u32; 4]) {
    f.extend([[a, b, c], [a, c, d]]);
}
fn skins(f: &mut Vec<[u32; 3]>, q: [u32; 4]) {
    let [a, b, c, d] = q.map(|i| 2 * i);
    quad(f, [a, b, c, d]);
    quad(f, [a + 1, d + 1, c + 1, b + 1]);
}

fn triangle(f: &mut Vec<[u32; 3]>, a: u32, b: u32, c: u32) {
    f.extend([[2 * a, 2 * b, 2 * c], [2 * a + 1, 2 * c + 1, 2 * b + 1]]);
}

// Join two intervals on one edge to one on the opposite edge.
fn step(f: &mut Vec<[u32; 3]>, [l, m, r]: [u32; 3], [p, q]: [u32; 2], reverse: bool) {
    for [s, t] in [[l, p], [p, q], [q, r]] {
        let (s, t) = if reverse { (t, s) } else { (s, t) };
        triangle(f, m, s, t);
    }
}

fn mid(a: Uv, b: Uv) -> Uv {
    from_fn(|i| (a[i] + b[i]) * 0.5)
}
fn gap(a: Point, b: Point) -> f64 {
    let d = sub(a, b);
    dot(d, d).sqrt()
}

// A cluster of openings near an edge can leave thin strips far
// beyond the last cut. Share a few rows across that clear span
// without sending the added edges through another opening.
fn balance_margins(
    axes: &mut [Vec<f64>; 2],
    bands: &[Band],
    ends: Uv,
    point: &impl Fn(Uv) -> [Point; 2],
) {
    let distance = |i: usize, a: f64, b: f64| {
        let sample = |v| {
            let mut uv = ends.map(|x| x * 0.5);
            uv[i] = v;
            point(uv)[0]
        };
        gap(sample(a), sample(b))
    };
    let widest = [0, 1].map(|i| {
        axes[i]
            .windows(2)
            .map(|w| distance(i, w[0], w[1]))
            .fold(0., f64::max)
    });
    for (i, axis) in axes.iter_mut().enumerate() {
        if widest[1 - i] <= 0. || widest[i] <= 8. * widest[1 - i] {
            continue;
        }
        let mut samples = vec![0.];
        for ab in axis.windows(2) {
            let (a, b) = (ab[0], ab[1]);
            if bands.iter().all(|w| b <= w.lo[i] || a >= w.hi[i]) {
                let ratio = distance(i, a, b) / widest[1 - i];
                if ratio > 8. {
                    let n = ((ratio / 6.).ceil() as usize).min(4);
                    samples.extend((1..n).map(|k| a + (b - a) * k as f64 / n as f64));
                }
            }
            samples.push(b);
        }
        *axis = samples;
    }
}

struct Band {
    hole: Window,
    center: Uv,
    contour: Vec<Arc>,
    lo: Uv,
    hi: Uv,
}
impl Band {
    fn new(w: Window, all: &[Window], max: Uv, outline: &[Uv], pole: Uv) -> Self {
        // When the usual margin would span the full width of a slot,
        // a spoke can cross several unrelated surface cells. Keep that
        // margin local. On a traced contour keep the same fraction on
        // both axes so the radial samples stay near their own edge.
        const MARGIN: f64 = 0.15;
        let size: Uv = from_fn(|i| w.hi[i] - w.lo[i]);
        let (small, large) = (size[0].min(size[1]), size[0].max(size[1]));
        let pad: Uv = from_fn(|i| {
            let mut space = w.lo[i].min(max[i] - w.hi[i]);
            for b in all {
                let d = (b.lo[i] - w.hi[i]).max(w.lo[i] - b.hi[i]);
                if d > 1e-10 {
                    space = space.min(d);
                }
            }
            let span = if large * MARGIN <= small {
                size[i]
            } else if outline.is_empty() {
                small
            } else {
                small * (size[i] / large)
            };
            (space * 0.4).min(span * MARGIN)
        });
        Self {
            hole: w,
            center: w.center(pole),
            contour: if outline.is_empty() {
                vec![]
            } else {
                w.arcs(outline)
            },
            lo: from_fn(|i| w.lo[i] - pad[i]),
            hi: from_fn(|i| w.hi[i] + pad[i]),
        }
    }
    // Intersect the same parametric curves used by the solid with the
    // ray to a frame sample. Keep the cheaper square map for plain slots.
    fn target(&self, p: Uv, c: Uv) -> Uv {
        let ray = from_fn(|k| p[k] - c[k]);
        for &arc in &self.contour {
            let [a, b, d] = arc.0.map(|q| cross2(from_fn(|k| q[k] - c[k]), ray));
            if a >= 0. && d <= 0. {
                let mut t = 0.;
                roots([a, b, d], |v| {
                    if (-1e-10..=1. + 1e-10).contains(&v) {
                        t = v.clamp(0., 1.);
                    }
                });
                return arc.at(t);
            }
        }
        unreachable!("a validated contour covers each direction")
    }

    // Start at all corners and tangent joins, including narrow ridges
    // that a midpoint error check on the surrounding grid could skip.
    fn landmarks(&self, path: &mut Vec<(Uv, Option<u32>)>) {
        if self.contour.is_empty() {
            return;
        }
        let c = self.center;
        let marks: Vec<Uv> = self
            .contour
            .iter()
            .map(|a| {
                let ray: Uv = from_fn(|i| a.0[0][i] - c[i]);
                let hit =
                    |i: usize| ray[i] / (if ray[i] > 0. { self.hi[i] } else { self.lo[i] } - c[i]);
                let scale = hit(0).max(hit(1));
                from_fn(|i| c[i] + ray[i] / scale)
            })
            .collect();
        let old = std::mem::take(path);
        for (i, &(a, id)) in old.iter().enumerate() {
            let b = old[(i + 1) % old.len()].0;
            path.push((a, id));
            let k = usize::from(a[0] == b[0]);
            let mut ts: Vec<_> = marks
                .iter()
                .filter(|p| (p[1 - k] - a[1 - k]).abs() < 1e-9)
                .map(|p| (p[k] - a[k]) / (b[k] - a[k]))
                .filter(|&t| t > 1e-8 && t < 1. - 1e-8)
                .collect();
            ts.sort_by(f64::total_cmp);
            for t in ts {
                path.push((from_fn(|j| a[j] + t * (b[j] - a[j])), None));
            }
        }
    }

    // Move down a spoke from the square frame to the matching point
    // on a straight or quadratic. Each corner runs over two half sides.
    fn uv(&self, p: Uv, t: f64) -> Uv {
        let r = self.hole.round;
        let c = self.center;
        if !self.contour.is_empty() {
            let end = self.target(p, c);
            return from_fn(|k| p[k] + t * (end[k] - p[k]));
        }
        // The surrounding mesh may be asymmetric. Parameterize each
        // half independently so the cut stays centered on the design.
        let s: Uv = from_fn(|k| {
            let edge = if p[k] >= c[k] { self.hi[k] } else { self.lo[k] };
            (p[k] - c[k]) / (edge - c[k]).abs()
        });
        let d = if r == 0. {
            0.
        } else {
            (s[0].abs().min(s[1].abs()) + r - 1.).max(0.).powi(2) / (4. * r)
        };
        from_fn(|k| {
            p[k] + t * (c[k] + (s[k] - d * s[k].signum()) * (self.hole.hi[k] - c[k]) - p[k])
        })
    }

    fn refine(
        &self,
        path: &mut Vec<(Uv, Option<u32>)>,
        point: &impl Fn(Uv) -> [Point; 2],
        tol: f64,
    ) -> Result<Vec<usize>> {
        let mut depth = vec![1; path.len()];
        for _ in 0..20 {
            let mut next = Vec::new();
            let mut counts = Vec::new();
            for (i, &(a, id)) in path.iter().enumerate() {
                let n = depth[i];
                let mut deeper = false;
                let b = path[(i + 1) % path.len()].0;
                let uv = |p, k| self.uv(p, k as f64 / n as f64);
                let along = |p: Uv| point(self.uv(p, 1.));
                let (l, r, m) = (along(a), along(b), along(mid(a, b)));
                let mut split = crate::sweep::route::warp([l[0], r[0], r[1], l[1]]) > 0.3 * tol;
                for h in 0..2 {
                    split |= gap(m[h], mix(l[h], r[h], 0.5)) > 0.55 * tol;
                }
                for k in 0..n {
                    let q = [uv(a, k), uv(b, k), uv(b, k + 1), uv(a, k + 1)];
                    let samples = q.map(point);
                    for (j, o) in [(0, 2), (1, 3), (0, 1), (0, 3), (1, 2), (3, 2)] {
                        let center = point(mid(q[j], q[o]));
                        for (h, c) in center.into_iter().enumerate() {
                            let p = samples.map(|s| s[h]);
                            if gap(c, mix(p[j], p[o], 0.5)) > tol * 0.72 {
                                if o == 1
                                    || j == 3
                                    || ((j + 2 == o) && gap(p[0], p[1]) >= gap(p[0], p[3]))
                                {
                                    split = true
                                } else {
                                    deeper = true
                                }
                            }
                        }
                    }
                }
                next.push((a, id));
                counts.push(if deeper && !split { 2 * n } else { n });
                if split {
                    next.push((mid(a, b), None));
                    counts.push(n);
                }
            }
            if counts == depth {
                // Share each spoke and limit neighboring levels to a 2:1 step.
                let len = depth.len();
                for i in 0..len {
                    counts[i] = depth[i].max(depth[(i + len - 1) % len]);
                }
                let start = counts.iter().enumerate().max_by_key(|a| a.1).unwrap().0;
                for j in 1..len {
                    for (k, m) in [
                        (start + j, start + j - 1),
                        (start + len - j, start + len - j + 1),
                    ] {
                        counts[k % len] = counts[k % len].max(counts[m % len] / 2);
                    }
                }
                return Ok(counts);
            }
            if counts.iter().sum::<usize>() > MAX_TRIANGLES / 4 {
                break;
            }
            depth = counts;
            *path = next;
        }
        Err("sheet window exceeds mesh budget. Increase chord tolerance".into())
    }
}

impl Sheet {
    pub(in crate::sweep::sheet) fn trim_mesh(
        &self,
        blocks: &[Block<4>],
        mut axes: [Vec<f64>; 2],
        tol: f64,
    ) -> Result<Mesh> {
        let g = self.grid;
        let ends = [g.spans() as f64, (g.rows - 1) as f64];
        let point = |[u, v]: Uv| {
            let i = (u as usize).min(g.spans() - 1);
            let j = (v as usize).min(g.rows - 2);
            blocks[j * g.spans() + i].map(|net| fair::evaluate(&net, u - i as f64, v - j as f64)[0])
        };
        let holes: Vec<_> = (0..self.opening_count()).map(|i| self.opening(i)).collect();
        let mut bands: Vec<_> = holes
            .iter()
            .enumerate()
            .map(|(i, &w)| {
                let (outline, pole) = self.contour(i);
                Band::new(w, &holes, ends, outline, *pole)
            })
            .collect();
        for (i, axis) in axes.iter_mut().enumerate() {
            // Split a knot span at frame lines and redistribute each
            // interval. Keep its original maximum step, avoiding slivers
            // from a cut line just beside a regular sample.
            let mut cuts: Vec<_> = (0..=ends[i] as usize).map(|v| v as f64).collect();
            for band in &mut bands {
                let pad = band.hi[i] - band.hole.hi[i];
                for (edge, dir) in [(&mut band.lo[i], -1.), (&mut band.hi[i], 1.)] {
                    // Snap the mesh frame only. Keep 45% of the padding.
                    // Even expanded, two frames leave a gap (2 × 0.4 × 1.2 < 1).
                    if let Some(&x) = cuts
                        .iter()
                        .filter(|&&x| (-0.55 * pad..=0.2 * pad).contains(&((x - *edge) * dir)))
                        .min_by(|x, y| (*x - *edge).abs().total_cmp(&(*y - *edge).abs()))
                    {
                        *edge = x;
                    }
                    cuts.push(*edge);
                }
            }
            cuts.sort_by(f64::total_cmp);
            cuts.dedup_by(|a, b| (*a - *b).abs() < 1e-10);
            let mut steps = vec![0; ends[i] as usize];
            for &v in axis.iter().filter(|&&v| v < ends[i]) {
                steps[v as usize] += 1usize;
            }
            axis.clear();
            for pair in cuts.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                let n = (((b - a) * steps[((a + b) * 0.5) as usize] as f64 - 1e-10).ceil()
                    as usize)
                    .max(1);
                axis.extend((0..n).map(|j| a + (b - a) * j as f64 / n as f64));
            }
            axis.push(ends[i]);
        }
        balance_margins(&mut axes, &bands, ends, &point);
        let [xs, ys] = &axes;
        let (nx, ny) = (xs.len() - 1, ys.len() - 1);
        let check = |n: usize| {
            if n > MAX_TRIANGLES / 4 {
                Err("sheet window exceeds triangle budget".to_owned())
            } else {
                Ok(())
            }
        };
        check((nx + 1) * (ny + 1))?;
        let id =
            |x: usize, y: usize| (y * (nx + 1) + if x == nx && g.closed { 0 } else { x }) as u32;
        let mut uv: Vec<_> = ys
            .iter()
            .flat_map(|&y| xs.iter().map(move |&x| [x, y]))
            .collect();
        let push = |uv: &mut Vec<Uv>, p| {
            uv.push(p);
            (uv.len() - 1) as u32
        };
        // Keep the ordinary mesh as both a fallback and a strict face budget.
        let scale = strips::flat_scale(self);
        let mut trial = scale.map(|scale| (scale, fine::Rows::default()));
        let grid_len = uv.len();
        let mut extra = BTreeMap::new();
        let mut faces = vec![];
        let wall = |f: &mut Vec<_>, a: u32, b: u32| quad(f, [2 * b, 2 * a, 2 * a + 1, 2 * b + 1]);
        for band in &bands {
            let locate = |k: usize, val: f64| axes[k].partition_point(|&x| x < val - 1e-10);
            let [l, b] = from_fn(|k| locate(k, band.lo[k]));
            let [r, t] = from_fn(|k| locate(k, band.hi[k]));
            let mut path: Vec<_> = (l..r)
                .map(|x| id(x, b))
                .chain((b..t).map(|y| id(r, y)))
                .chain((l + 1..=r).rev().map(|x| id(x, t)))
                .chain((b + 1..=t).rev().map(|y| id(l, y)))
                .map(|i| (uv[i as usize], Some(i)))
                .collect();
            band.landmarks(&mut path);
            let depth = band.refine(&mut path, &point, tol)?;
            check(uv.len() + path.len() + depth.iter().sum::<usize>())?;
            if let Some((scale, rows)) = &mut trial {
                if !band.contour.is_empty()
                    || depth.iter().any(|&n| n > 1)
                    || !rows.add(band, &path, *scale, self.thickness, &uv[..grid_len])
                {
                    trial = None;
                }
            }
            let mut ring = Vec::new();
            let mut prev = 0;
            let mut split = vec![];
            for &(p, i) in path.iter().chain(&path[..1]) {
                if let Some(j) = i {
                    if !split.is_empty() {
                        split.reverse();
                        extra.insert((j, prev), std::mem::take(&mut split));
                    }
                    prev = j;
                    ring.push(j)
                } else {
                    let j = push(&mut uv, p);
                    split.push(j);
                    ring.push(j)
                }
            }
            let spokes: Vec<_> = path
                .iter()
                .zip(depth)
                .zip(ring)
                .map(|((&(p, _), n), first)| {
                    std::iter::once(first)
                        .chain((1..=n).map(|i| push(&mut uv, band.uv(p, i as f64 / n as f64))))
                        .collect::<Vec<_>>()
                })
                .collect();
            for i in 0..spokes.len() {
                let a = &spokes[i];
                let b = &spokes[(i + 1) % spokes.len()];
                let (x, y) = (a.len() - 1, b.len() - 1);
                wall(&mut faces, b[y], a[x]);
                for k in 0..x.min(y) {
                    if x == y {
                        skins(&mut faces, [a[k], b[k], b[k + 1], a[k + 1]]);
                        continue;
                    }
                    let (wide, narrow) = if x > y { (a, b) } else { (b, a) };
                    let [l, m, r] = [0, 1, 2].map(|j| wide[2 * k + j]);
                    let (p, q) = (narrow[k], narrow[k + 1]);
                    step(&mut faces, [l, m, r], [p, q], x < y);
                }
            }
        }
        let mut adjust = vec![];
        let mut fill =
            |uv: &mut Vec<Uv>, extra: &BTreeMap<_, _>, faces: &mut Vec<[u32; 3]>, dense: bool| {
                let trial = dense.then_some(&mut adjust);
                let connected =
                    strips::connect(scale, ends, extra, uv, (nx + 1) as u32, faces, trial);
                // The bowed frames need full rows along every subdivided side.
                if dense && connected.len() != extra.len() {
                    return None;
                }
                let mut plain = vec![];
                for y in 0..ny {
                    for x in 0..nx {
                        let center = mid([xs[x], ys[y]], [xs[x + 1], ys[y + 1]]);
                        if bands
                            .iter()
                            .any(|w| (0..2).all(|k| center[k] > w.lo[k] && center[k] < w.hi[k]))
                        {
                            continue;
                        }
                        let [a, b, c, d] = [id(x, y), id(x + 1, y), id(x + 1, y + 1), id(x, y + 1)];
                        if y == 0 {
                            wall(faces, a, b)
                        }
                        if y + 1 == ny {
                            wall(faces, c, d)
                        }
                        if !g.closed && x == 0 {
                            wall(faces, d, a)
                        }
                        if !g.closed && x + 1 == nx {
                            wall(faces, b, c)
                        }
                        let edges = [(a, b), (b, c), (c, d), (d, a)];
                        if let Some(side) = edges.iter().position(|e| extra.contains_key(e)) {
                            if connected.contains(&edges[side]) {
                                continue;
                            }
                            let start = faces.len();
                            let m = 2 * push(uv, center);
                            for (u, v) in edges {
                                let mut i = 2 * u;
                                for &j in extra.get(&(u, v)).into_iter().flatten().chain([&v]) {
                                    faces.extend([[m, i, 2 * j], [m + 1, 2 * j + 1, i + 1]]);
                                    i = 2 * j;
                                }
                            }
                            // One split side, at least eight spokes. Each step has
                            // one triangle outside and its reversed partner inside.
                            let cuts = extra[&edges[side]].len();
                            let fan = faces[start..].as_chunks_mut::<2>().0;
                            if cuts >= 4 && fan.len() == cuts + 4 {
                                redirect_corners(fan, side, |i| point(uv[i as usize / 2]), tol);
                            }
                        } else if dense {
                            plain.push([a, b, c, d]);
                        } else {
                            skins(
                                faces,
                                if (x + y) % 2 == 0 {
                                    [a, b, c, d]
                                } else {
                                    [b, c, d, a]
                                },
                            );
                        }
                    }
                }
                Some(plain)
            };
        let _ = fill(&mut uv, &extra, &mut faces, false);
        if faces.len() > MAX_TRIANGLES {
            return Err("sheet exceeds triangle budget".into());
        }
        if let Some((scale, mut rows)) = trial {
            if let Some(rows) = fill(&mut rows.uv, &rows.cuts, &mut rows.faces, true)
                .and_then(|cells| rows.finish(scale, faces.len(), cells, adjust))
            {
                return Ok(rows.mesh(point));
            }
        }
        let mut m = Mesh {
            vertices: uv.into_iter().flat_map(point).collect(),
            faces,
        };
        crate::sweep::compact(&mut m);
        Ok(m)
    }
}

// At one densely split edge, try redirecting both corner spokes.
// Keep the entire fan unless minimum angle and smoothness improve on
// both skins. Nearly planar fans already pair well as quads.
fn redirect_corners(
    fan: &mut [[[u32; 3]; 2]],
    side: usize,
    points: impl Fn(u32) -> [Point; 2],
    tol: f64,
) {
    let count = fan.len();
    // The split edge spans count - 3 steps. At either end the
    // two neighboring triangles are [o,a,b] and [o,b,c].
    let ends = [side, side + count - 3].map(|corner| {
        let i = (corner + count - 1) % count;
        let j = corner % count;
        let [o, a, b] = fan[i][0];
        (i, j, [o, a, b, fan[j][0][2]])
    });
    let mut steep = false;
    for (_, _, ids) in ends {
        let pts = ids.map(&points);
        for h in 0..2 {
            let p = pts.map(|v| v[h]);
            let e = from_fn::<_, 4, _>(|k| sub(p[(k + 1) % 4], p[k]));
            let n = from_fn::<_, 4, _>(|k| cross(e[k], e[(k + 1) % 4]));
            let squared = |u| dot(u, u);
            let cosine =
                |i: usize, j: usize| dot(n[i], n[j]) / (squared(n[i]) * squared(n[j])).sqrt();
            // Sine squared at the smallest angle, opposite the shortest edge.
            let angle = |i: usize| {
                let x = squared(e[i]);
                let y = squared(e[(i + 1) % 4]);
                let z = squared(sub(p[i], p[(i + 2) % 4]));
                squared(n[i]) / (x * y).max(z * x.max(y))
            };
            let (old, new) = (cosine(0, 2), cosine(1, 3));
            // Stay on the same side of the surface and bound the
            // gap between diagonals to a tenth of the chord target.
            let axis = cross(sub(p[2], p[0]), sub(p[3], p[1]));
            if !(old > 0.95
                && new > old + 1e-12
                && new > 0.99
                && dot(n[0], n[1]) > 0.
                && angle(1).min(angle(3)) > angle(0).min(angle(2))
                && dot(axis, e[0]).abs() <= 0.1 * tol * squared(axis).sqrt())
            {
                return;
            }
            // Protect any corner that could already be a quad from
            // either plane. Require a real bend somewhere in the fan.
            if old < QUAD_COSINE {
                steep = true;
            } else if dot(n[0], e[2]).abs() <= QUAD_WARP * squared(n[0]).max(squared(n[2])).sqrt() {
                return;
            }
        }
    }
    if !steep {
        return;
    }
    for (i, j, [o, a, b, c]) in ends {
        fan[i] = [[o, a, c], [o + 1, c + 1, a + 1]];
        fan[j] = [[a, b, c], [a + 1, c + 1, b + 1]];
    }
}
