//! Sweep ordered lips across the common visible sheet. Never weld independent tools.
use super::*;
use crate::mesh::MAX_TRIANGLES;
fn sample(q: &Pocket, z: f64) -> Point {
    let j = q
        .rows
        .partition_point(|p| p[0] < z)
        .clamp(1, q.rows.len() - 1);
    interpolate(q.rows[j - 1], q.rows[j], z)
}
// Between consecutive events each boundary is affine. Its order at
// both ends suffices to prove clearance even when two tools lean.
pub(super) fn separate(cuts: &[Pocket]) -> Result<()> {
    for (i, p) in cuts.iter().enumerate() {
        for (j, q) in cuts[..i].iter().enumerate() {
            let [a, b] = p.limits();
            let [c, d] = q.limits();
            let (lo, hi) = (a.max(c), b.min(d));
            if lo - hi >= 0.001 - EPS {
                continue;
            }
            // Across a sub-micron gap compare the nearest two ends.
            let mut order = None;
            for z in p
                .rows
                .iter()
                .chain(&q.rows)
                .map(|v| v[0])
                .filter(|&z| z >= lo && z <= hi.max(lo))
            {
                let ([_, l, h], [_, u, v]) = (sample(p, z.min(b)), sample(q, z.min(d)));
                if (u - h).max(l - v) < 0.001 - EPS
                    || order.replace(l < u).is_some_and(|o| o != (l < u))
                {
                    return Err(format!(
                        "pocket openings {} and {} meet. Leave at least 1 um between them",
                        j + 1,
                        i + 1
                    ));
                }
            }
        }
    }
    Ok(())
}

#[derive(Default)]
struct Row {
    points: Vec<u32>,
    rails: Vec<usize>,
    lips: Vec<Option<[usize; 2]>>,
}
impl Row {
    // A tool can start or end inside a strip. Include those additional
    // vertices along its horizontal edge exactly once.
    fn connect(&self, next: &Row, m: &mut Mesh) -> Result<()> {
        let mut bounds = self
            .rails
            .iter()
            .zip(&next.rails)
            .map(|(&i, &j)| ([i, j], false))
            .collect::<Vec<_>>();
        for (a, b) in self.lips.iter().zip(&next.lips) {
            if let (Some(l), Some(h)) = (a, b) {
                for k in 0..2 {
                    bounds.push(([l[k], h[k]], true));
                }
            }
        }
        bounds.sort_unstable();
        let mut inside = false;
        for w in bounds.windows(2) {
            let [([u, v], switch), ([a, b], _)] = w else {
                unreachable!()
            };
            if v > b {
                return Err("pocket ordering changed between samples".into());
            }
            inside ^= *switch;
            if inside {
                continue;
            }
            let lo = &self.points[*u..=*a];
            let hi = &next.points[*v..=*b];
            for p in lo.windows(2) {
                m.faces.push([p[0], p[1], hi[0]])
            }
            for p in hi.windows(2) {
                m.faces.push([*lo.last().unwrap(), p[1], p[0]])
            }
        }
        Ok(())
    }
}
// Additional rows establish ordering across tools but should not
// subdivide unrelated columns. Keep corners, crossings and host stations.
#[derive(Default, Clone)]
struct Chain {
    last: Option<u32>,
    span: Vec<u32>,
    near_lip: bool,
}
impl Chain {
    fn add(&mut self, id: u32, keep: bool, pitch: f64, targets: &mut [u32], m: &Mesh) {
        if !keep {
            self.span.push(id);
            return;
        }
        if let Some(a) = self.last {
            // All cuts share a temporary event grid. Keep sparse anchors
            // at the local strip scale before shortening a crowded run.
            // Otherwise a distant endpoint can acquire a long, skinny fan
            // or force every intermediate contraction to fail.
            let z = |v: u32| m.vertices[v as usize][2];
            let mut lo = a;
            for &p in &self.span {
                if z(p) - z(lo) >= pitch && z(id) - z(p) > 0.5 * pitch {
                    lo = p;
                }
                targets[p as usize] = lo;
            }
            let mut hi = id;
            for p in self.span.drain(..).rev() {
                let to = &mut targets[p as usize];
                if *to == p {
                    hi = p
                } else if z(hi) - z(p) < z(p) - z(*to) {
                    *to = hi
                }
            }
        }
        self.last = Some(id);
    }
}
impl Pocket {
    pub(in super::super) fn sheet(
        &self,
        r: &Route,
        m: &mut Mesh,
        n: u32,
        stations: &[f64],
        steps: usize,
        seams: &mut Seams,
    ) -> Result<()> {
        let first = m.faces.len();
        let exit = seams.walls[0].entry.is_some();
        let sheets = r.sheets();
        let cuts = sheets[usize::from(exit)];
        // Count uncut strips on each flank. With none, both visible
        // sheets use the very same rail. With one, stitch the strip once.
        let mut gap = [2; 2];
        if let Some(other) = sheets[usize::from(!exit)].first() {
            let n = n as usize;
            gap = [
                (self.edge + n - (other.edge + other.width) % n) % n,
                (other.edge + n - (self.edge + self.width) % n) % n,
            ];
        }
        let shared = |i| (i == 0 && gap[0] == 0) || (i == self.width && gap[1] == 0);
        let [lo, hi] = Self::range(cuts);
        let z = |i: usize| r.frame(stations[i])[0][2];
        let a = (0..stations.len())
            .rfind(|&i| z(i) < lo)
            .ok_or("missing lower shoulder")?;
        let b = (a + 1..stations.len())
            .find(|&i| z(i) > hi)
            .ok_or("missing upper shoulder")?;
        let mut zs = cuts
            .iter()
            .flat_map(|q| q.rows.iter().map(|p| p[0]))
            .collect::<Vec<_>>();
        zs.extend((a..=b).map(z));
        zs.sort_by(f64::total_cmp);
        zs.dedup_by(|p, q| (*p - *q).abs() < EPS);
        if zs.len() * (self.width + 3 + cuts.len() * 4) * 2 > MAX_TRIANGLES {
            return Err("pocket mesh budget exceeded".into());
        }
        let mut tools = vec![];
        for (q, link) in cuts.iter().zip(&mut seams.walls) {
            let [l, h] = q.limits();
            let start = zs.partition_point(|v| *v < l - EPS);
            let end = zs.partition_point(|v| *v <= h + EPS);
            if end <= start + 1 {
                return Err("pocket opening smaller than mesh resolution".into());
            }
            let rows = zs[start..end]
                .iter()
                .map(|&v| sample(q, v))
                .collect::<Vec<_>>();
            if m.faces.len() + 4 * q.rows.len() * (steps + 1) > MAX_TRIANGLES {
                return Err("pocket mesh budget exceeded".into());
            }
            let (base, ends) = q.walls(r, m, &rows, steps, link)?;
            tools.push((start..end, base, ends));
        }
        let index = |s: usize, k: usize| s as u32 * n + ((self.edge + k) as u32) % n;
        let mut targets = (0..m.vertices.len() as u32).collect::<Vec<_>>();
        let mut columns = vec![Chain::default(); self.width + 1];
        let mut borders = vec![Chain::default(); 2 * cuts.len()];
        let front = m.faces.len();
        let mut prev: Option<Row> = None;
        let mut station = a;
        for (j, &h) in zs.iter().enumerate() {
            let full = station <= b && (z(station) - h).abs() <= EPS;
            let mut row = Row::default();
            let mut points = vec![];
            for (span, id, _) in &tools {
                if span.contains(&j) {
                    let i = id + 2 * (j - span.start) as u32;
                    for v in [i, i + 1] {
                        points.push((self.local(m.vertices[v as usize])[0], v));
                    }
                }
            }
            let mut rails = vec![];
            for k in 0..=self.width {
                let xy = self.rail(r, k, h);
                rails.push(xy[0]);
                if points.iter().any(|(x, _)| (x - xy[0]).abs() <= EPS) {
                    continue;
                }
                let id = if exit && shared(k) {
                    seams.flanks[j][usize::from(k == 0)]
                } else if full {
                    index(station, k)
                } else {
                    let i = m.vertices.len() as u32;
                    m.vertices.push(self.point(xy, h));
                    i
                };
                points.push((xy[0], id));
            }
            points.sort_by(|a, b| a.0.total_cmp(&b.0));
            row.points = points.iter().map(|v| v.1).collect();
            row.rails = rails
                .iter()
                .map(|x| points.partition_point(|p| p.0 < *x - EPS))
                .collect();
            if row.rails.last().is_none_or(|&i| i >= row.points.len()) {
                return Err("missing outer rail of pocket".into());
            }
            for ((span, id, ends), link) in tools.iter().zip(&mut seams.walls) {
                row.lips.push(if span.contains(&j) {
                    let i = id + 2 * (j - span.start) as u32;
                    // Both endpoints were inserted before the rails.
                    let [Some(l), Some(h)] =
                        [i, i + 1].map(|v| row.points.iter().position(|&p| p == v))
                    else {
                        return Err("missing pocket border".into());
                    };
                    if l >= h {
                        return Err("pocket border reversed".into());
                    }
                    let pair = [l, h];
                    let top = j == span.end - 1;
                    if j == span.start || top {
                        link.panel(
                            m,
                            ends[usize::from(top)],
                            &row.points[pair[0]..=pair[1]],
                            !top,
                        )?;
                    }
                    Some(pair)
                } else {
                    None
                });
            }
            targets.extend(targets.len() as u32..m.vertices.len() as u32);
            for (i, col) in columns.iter_mut().enumerate() {
                let at = row.rails[i];
                let keep = full
                    || shared(i)
                    || row.lips.iter().enumerate().any(|(idx, v)| {
                        v.is_some_and(|[l, h]| {
                            l == at
                                || h == at
                                || l < at
                                    && at < h
                                    && (j == tools[idx].0.start || j + 1 == tools[idx].0.end)
                        })
                    });
                // Only a rail beside an opening can acquire its fan.
                // A remote rail keeps the original endpoint contraction.
                col.near_lip |= row
                    .lips
                    .iter()
                    .flatten()
                    .flatten()
                    .any(|&j| at.abs_diff(j) <= 1);
                let pitch = if keep && std::mem::take(&mut col.near_lip) {
                    let left = i.saturating_sub(1);
                    let right = (i + 1).min(self.width);
                    let width = sub(
                        m.vertices[index(a, right) as usize],
                        m.vertices[index(a, left) as usize],
                    );
                    0.6 * dot(width, width).sqrt() / (right - left) as f64
                } else {
                    f64::INFINITY
                };
                col.add(row.points[at], keep, pitch, &mut targets, m);
            }
            for (i, lip) in row.lips.iter().enumerate() {
                if let Some(pair) = lip {
                    let keep = full || cuts[i].rows.iter().any(|v| (v[0] - h).abs() <= EPS);
                    for k in 0..2 {
                        borders[i * 2 + k].add(
                            row.points[pair[k]],
                            keep,
                            f64::INFINITY,
                            &mut targets,
                            m,
                        );
                    }
                }
            }
            let (u, v) = (row.points[0], *row.points.last().unwrap());
            if !exit && gap.iter().any(|&v| v <= 1) {
                seams.flanks.push([u, v]);
            }
            if let Some(p) = prev {
                p.connect(&row, m)?;
                let (l, r) = (p.points[0], *p.points.last().unwrap());
                if self.width + 1 == n as usize {
                    m.faces.extend([[r, l, v], [l, u, v]]);
                } else {
                    let flank = |k: usize, rail| {
                        if gap[k] == 0 {
                            None
                        } else if gap[k] == 1 {
                            exit.then(|| (seams.flanks[j - 1][1 - k], Some(seams.flanks[j][1 - k])))
                        } else {
                            let x = index(station - 1, rail);
                            Some((x, full.then_some(x + n)))
                        }
                    };
                    let left = flank(0, n as usize - 1);
                    let right = flank(1, self.width + 1);
                    if let Some((x, _)) = left {
                        m.faces.push([x, l, u]);
                    }
                    if let Some((y, _)) = right {
                        m.faces.push([r, y, v]);
                    }
                    if let Some((x, Some(a))) = left {
                        m.faces.push([x, u, a]);
                    }
                    if let Some((y, Some(b))) = right {
                        m.faces.push([y, b, v]);
                    }
                }
            }
            prev = Some(row);
            station += usize::from(full);
        }
        self.simplify(m, &targets, first, front);
        if m.faces.len() > MAX_TRIANGLES {
            return Err("pocket mesh budget exceeded".into());
        }
        Ok(())
    }

    fn simplify(&self, m: &mut Mesh, targets: &[u32], first: usize, front: usize) {
        // Only remove a temporary point by contracting an existing edge.
        // Its target is a fixed surface sample, never another temporary point.
        let mut edges = targets
            .iter()
            .enumerate()
            .filter(|&(i, &v)| v != i as u32)
            .map(|(i, &v)| {
                (
                    i as u32,
                    v,
                    (m.vertices[i][2] - m.vertices[v as usize][2]).abs(),
                )
            })
            .collect::<Vec<_>>();
        edges.sort_by(|a, b| a.2.total_cmp(&b.2));
        let mut faces = vec![Vec::new(); m.vertices.len()];
        for (i, f) in m.faces.iter().enumerate().skip(first) {
            for &v in f {
                if targets[v as usize] != v {
                    faces[v as usize].push(i)
                }
            }
        }
        let normal = |f: [u32; 3]| {
            let [a, b, c] = f.map(|u| m.vertices[u as usize]);
            cross(sub(b, a), sub(c, a))
        };
        for (v, to, _) in edges {
            let group = &faces[v as usize];
            let mapped = |f: [u32; 3]| f.map(|x| if x == v { to } else { x });
            let mut count = 0;
            if group.iter().all(|&k| {
                let f = m.faces[k];
                if f[0] == u32::MAX {
                    return true;
                }
                if f.contains(&to) {
                    count += 1;
                    return true;
                }
                let a = normal(f);
                let tri = mapped(f);
                let b = normal(tri);
                // A contraction onto a straight rim can leave a rounding-sized
                // normal pointing the right way. Keep its support point.
                let [p, q, r] = tri.map(|u| m.vertices[u as usize]);
                let scale = dot(sub(q, p), sub(q, p)) + dot(sub(r, p), sub(r, p));
                let facing = |x| self.local(x)[1];
                let span = |n| dot(n, n).sqrt();
                span(b) > 16. * f64::EPSILON * scale
                    && dot(a, b) > 0.94 * span(a) * span(b)
                    && (k < front || facing(a) * facing(b) > 0.02 * span(a) * span(b))
            }) && count == 2
            {
                for &i in group {
                    let f = &mut m.faces[i];
                    *f = if f.contains(&to) {
                        [u32::MAX; 3]
                    } else {
                        mapped(*f)
                    };
                }
            }
        }
        m.faces.retain(|f| f[0] != u32::MAX)
    }
}
