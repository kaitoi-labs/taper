use super::*;
const INVERTED: &str = "pocket leaves no room on the shoulder";
const SKIP: u32 = u32::MAX;
#[derive(Clone, Default)]
struct Band {
    base: Option<[u32; 2]>,
    extra: Vec<[u32; 2]>,
}

impl Pocket {
    pub(super) fn walls(
        &self,
        r: &Route,
        m: &mut Mesh,
        rows: &[Point],
        steps: usize,
        link: &mut Link,
    ) -> Result<(u32, [[u32; 2]; 2])> {
        let base = m.vertices.len() as u32;
        let lip = |k: usize| [0, 1].map(|j| base + 2 * k as u32 + j);
        let back = |k| lip(k + rows.len());
        let quad = |m: &mut Mesh, [a, b, c, d]: [u32; 4]| m.faces.extend([[a, b, d], [b, c, d]]);
        for &[z, l, h] in rows {
            m.vertices.extend([l, h].map(|x| self.ray(r, x, z)[0]));
        }
        if self.through {
            // The two faces share every tool knot and host crossing.
            // Join matching rows directly, with left and right reversed.
            if let Some((start, count)) = link.entry {
                if count != rows.len() {
                    return Err("inconsistent through-cut sampling".into());
                }
                let other = |i: usize| [start + 2 * i as u32 + 1, start + 2 * i as u32];
                for j in 1..rows.len() {
                    let [a, b] = lip(j - 1);
                    let [p, q] = lip(j);
                    let [u, v] = other(j - 1);
                    let [x, y] = other(j);
                    quad(m, [a, u, x, p]);
                    quad(m, [b, q, y, v]);
                }
            } else {
                link.entry = Some((base, rows.len()));
            }
            return Ok((base, [lip(0), lip(rows.len() - 1)]));
        }
        // A flat floor needs only the tool knots. Extra mouth samples
        // terminate on the planar side walls, regardless of host curvature.
        let mut j = 0;
        let mut keys = vec![0];
        for (i, w) in self.rows.windows(3).enumerate() {
            let [z, x, y] = w[1];
            let [_, a, b] = interpolate(w[0], w[2], z);
            if (x - a).abs().max((y - b).abs()) > 1e-9 {
                keys.push(i + 1)
            }
        }
        keys.push(self.rows.len() - 1);
        let nrow = keys.len();
        let pair = |k: usize| [2 * self.rows.len() - 1 - k, k];
        for (k, &row) in keys.iter().enumerate() {
            m.vertices.extend(pair(row).map(|i| self.bend(i, [1., 0.])));
            if k == 0 {
                continue;
            }
            let [u, v] = back(k - 1);
            let [p, q] = back(k);
            let shift = (steps * 2 * nrow) as u32;
            quad(m, [u, v, q, p].map(|v| v + shift));
            while j + 1 < rows.len() && rows[j + 1][0] <= self.rows[row][0] + EPS {
                let [a, b] = lip(j);
                j += 1;
                m.faces.extend([[a, u, lip(j)[0]], [v, b, lip(j)[1]]]);
            }
            m.faces.extend([[u, p, lip(j)[0]], [v, lip(j)[1], q]]);
        }
        for t in 1..=steps {
            let (s, c) = (PI * 0.5 * t as f64 / steps as f64).sin_cos();
            let delta = (2 * nrow) as u32;
            for &row in &keys {
                m.vertices.extend(pair(row).map(|i| self.bend(i, [c, s])));
            }
            let id = |i| back(i).map(|u| u + (t as u32 - 1) * delta);
            let wall = |m: &mut Mesh, a, b| quad(m, [a, b, b + delta, a + delta]);
            wall(m, id(0)[0], id(0)[1]);
            wall(m, id(nrow - 1)[1], id(nrow - 1)[0]);
            for k in 1..nrow {
                let [a, b] = id(k - 1);
                let [p, q] = id(k);
                wall(m, p, a);
                wall(m, b, q);
            }
        }
        Ok((base, [back(0), back(nrow - 1)]))
    }

    pub(in super::super) fn limits(&self) -> Pair {
        [self.rows[0][0], self.rows.last().unwrap()[0]]
    }
    pub(in super::super) fn patch(
        &self,
        r: &Route,
        m: &mut Mesh,
        n: u32,
        stations: &[f64],
        steps: usize,
        link: &mut Link,
    ) -> Result<()> {
        debug_assert_eq!(n as usize, r.corners.len());
        // A lip can double back across the chord of a moving rail. If
        // the sparse fan inverts, restore just this patch and follow the
        // rail at each lip event. The existing wall on a through cut
        // must retain its original end chains.
        let saved = (m.vertices.len(), m.faces.len(), link.clone());
        match self.stitch(r, m, false, stations, steps, link) {
            Err(e) if self.width > 1 && e == INVERTED => {
                m.vertices.truncate(saved.0);
                m.faces.truncate(saved.1);
                *link = saved.2;
                self.stitch(r, m, true, stations, steps, link)
            }
            result => result,
        }
    }
    fn stitch(
        &self,
        r: &Route,
        m: &mut Mesh,
        full_rows: bool,
        stations: &[f64],
        steps: usize,
        link: &mut Link,
    ) -> Result<()> {
        let n = r.corners.len() as u32;
        let [lo, hi] = self.limits();
        let edge = |i: usize| {
            [self.edge as u32, (self.edge as u32 + self.width as u32) % n].map(|j| i as u32 * n + j)
        };
        let z = |i: usize| r.frame(stations[i])[0][2];
        let a = (0..stations.len())
            .rfind(|&i| z(i) < lo)
            .ok_or("missing lower pocket shoulder")?;
        let b = (a + 1..stations.len())
            .find(|&i| z(i) > hi)
            .ok_or("missing upper pocket shoulder")?;
        let mut rows = self.rows.clone();
        for i in a + 1..b {
            let v = z(i);
            let j = self.rows.partition_point(|p| p[0] < v);
            if j > 0 && self.rows[j][0] - v > 1e-6 && v - self.rows[j - 1][0] > 1e-6 {
                rows.push(interpolate(self.rows[j - 1], self.rows[j], v));
            }
        }
        rows.sort_by(|a, b| a[0].total_cmp(&b[0]));
        if rows.len() * (self.width + 1) * 2 > crate::mesh::MAX_TRIANGLES {
            return Err("pocket mesh budget exceeded".into());
        }
        let (base, ends) = self.walls(r, m, &rows, steps, link)?;
        let lip = |k: usize| [base + 2 * k as u32, base + 2 * k as u32 + 1];
        let last = rows.len() - 1;
        // Each row carries the rail IDs clamped to the left and right
        // shoulders. A rail at either lip shares its vertex. Between
        // events the order is fixed, so a collapsed cell is just a
        // triangle (or absent), with no tolerance-based welding.
        let insert = self.lift.is_some();
        if insert {
            for f in &mut m.faces {
                f.swap(1, 2)
            }
        }
        let mut bands = vec![Band::default(); if insert { self.width } else { self.width * 2 }];
        let mut stack = vec![];
        let mut station = a + 1;
        let level = z;
        let mut outer = Vec::with_capacity(rows.len());
        for (k, &[z, l, h]) in rows.iter().enumerate() {
            let [u, v] = lip(k);
            let full = station < b && (level(station) - z).abs() <= 1e-6;
            station += usize::from(full);
            let mut row = Vec::with_capacity(self.width + 1);
            let mut xs = vec![f64::NEG_INFINITY];
            let mut end = vec![u];
            row.push([u, u, v]);
            for i in 1..self.width {
                let p = self.rail(r, i, z);
                let x = p[0];
                xs.push(x);
                let id = if (x - l).abs() <= EPS || (insert && x < l) {
                    u
                } else if (x - h).abs() <= EPS || (insert && x > h) {
                    v
                } else if !full_rows && !full && k != 0 && k != last {
                    SKIP
                } else {
                    let id = m.vertices.len() as u32;
                    m.vertices.push(self.point(p, z));
                    id
                };
                if x > l + EPS && x < h - EPS {
                    end.push(id)
                }
                row.push([if x < l { id } else { u }, id, if x > h { id } else { v }]);
            }
            row.push([u, v, v]);
            xs.push(f64::INFINITY);
            outer.push([row[1][0], row[self.width - 1][2]]);
            if k == 0 || k == last {
                let top = k == last;
                end.push(v);
                link.panel(m, ends[usize::from(top)], &end, top == insert)?;
            }
            // Only stations cross the entire width. A new sample on
            // a lip or a crossing ends on the immediately adjacent strip.
            let mut add = |j: usize, column: usize, index: usize| {
                let pair = [row[j][column], row[j + 1][column]];
                let band = &mut bands[index];
                if pair.contains(&SKIP) {
                    if pair != [SKIP; 2] {
                        band.extra.push(pair)
                    }
                } else if let Some(previous) = band.base.replace(pair) {
                    self.bridge(m, previous, pair, &band.extra, &mut stack)?;
                    band.extra.clear();
                }
                Ok::<_, String>(())
            };
            if insert {
                for j in 0..self.width {
                    add(j, 1, j)?
                }
                continue;
            }
            for j in 1..self.width {
                add(j, 0, j)?;
                add(j - 1, 2, j + self.width)?;
            }
            if k == 0 || k == last {
                let top = k == last;
                let base = (if top { b } else { a }) as u32 * n;
                for i in 0..self.width {
                    let mut ids = vec![];
                    if i > 0 {
                        ids.push(row[i][1]);
                    }
                    for (x, id) in [(l, u), (h, v)] {
                        if xs[i] + EPS < x && x < xs[i + 1] - EPS {
                            ids.push(id)
                        }
                    }
                    if i + 1 < self.width {
                        ids.push(row[i + 1][1])
                    }
                    panel(
                        m,
                        [i, i + 1].map(|j| base + (self.edge + j) as u32 % n),
                        &ids,
                        top,
                    );
                }
            }
        }
        // The two outer rails stay on the uncut host sampling. Only
        // vertices strictly inside the affected band have been replaced.
        if insert {
            return Ok(());
        }
        let mut first = 0;

        for i in a..b {
            let z = m.vertices[edge(i + 1)[0] as usize][2];
            let last = rows.partition_point(|p| p[0] <= z + 1e-6) - 1;
            for side in 0..2 {
                self.shoulder(
                    m,
                    [edge(i)[side], edge(i + 1)[side]],
                    outer[first..=last]
                        .iter()
                        .map(|p| p[side])
                        .filter(|&id| id != SKIP),
                    side,
                    &mut stack,
                )?;
            }
            first = last;
        }
        if m.faces.len() > crate::mesh::MAX_TRIANGLES {
            return Err("pocket mesh budget exceeded".into());
        }
        Ok(())
    }
    // The intermediate rows have at most one endpoint each. Group
    // consecutive points on one side and close each monotone chain
    // against the next available point on the opposite rail.
    fn bridge(
        &self,
        m: &mut Mesh,
        mut low: [u32; 2],
        high: [u32; 2],
        mut extra: &[[u32; 2]],
        stack: &mut Vec<u32>,
    ) -> Result<()> {
        if extra.is_empty() {
            let ([a, b], [d, c]) = (low, high);
            if a != b {
                m.faces.push([a, b, d])
            }
            if c != d {
                m.faces.push([b, c, d])
            }
            return Ok(());
        }
        loop {
            let side = usize::from(extra[0][0] == SKIP);
            let opposite = 1 - side;
            let n = extra.iter().take_while(|p| p[side] != SKIP).count();
            let last = n == extra.len();
            let upper = if last {
                high[opposite]
            } else {
                extra[n][opposite]
            };
            let chain = std::iter::once(low[side])
                .chain(extra[..n].iter().map(|p| p[side]))
                .chain(last.then_some(high[side]));
            self.shoulder(m, [low[opposite], upper], chain, opposite, stack)?;
            if last {
                break;
            }
            low[opposite] = upper;
            low[side] = extra[n - 1][side];
            extra = &extra[n..];
            // The opposite point already formed the end of this fan.
            // It becomes the new base for the next chain.
        }
        Ok(())
    }
    // Each station interval has one straight outer edge but the inner
    // chain can turn back sharply near a rounded corner. Clip only
    // convex ears as the chain rises, then close the remaining fan from
    // above. Connecting in height order alone can invert a triangle.
    fn shoulder(
        &self,
        m: &mut Mesh,
        [a, b]: [u32; 2],
        inner: impl Iterator<Item = u32>,
        side: usize,
        stack: &mut Vec<u32>,
    ) -> Result<()> {
        let point = |id: u32| {
            let p = m.vertices[id as usize];
            let x = self.local(p)[0];
            [if side == 0 { x } else { -x }, p[2]]
        };
        let area = |i, j, k| {
            let [[x, z], [u, v], [p, q]] = [i, j, k].map(point);
            (u - x) * (q - z) - (v - z) * (p - x)
        };
        let mut triangle = |i, j, k| m.faces.push(if side == 0 { [i, j, k] } else { [j, i, k] });
        stack.clear();
        stack.push(a);
        for k in inner {
            if k == a || k == b || stack.last() == Some(&k) {
                continue;
            }
            while let [.., i, j] = stack[..] {
                // Prefer the less oblique connection and keep collinear
                // samples of a single cutter edge on the boundary.
                let score = area(i, j, k);
                if score <= 1e-10 || (i == a && area(b, j, k) > score + 1e-10) {
                    break;
                }
                triangle(i, j, k);
                stack.pop();
            }
            stack.push(k);
        }
        for pair in stack.windows(2) {
            let (i, j) = (pair[0], pair[1]);
            if area(i, j, b) <= 0. {
                return Err(INVERTED.into());
            }
            triangle(i, j, b);
        }
        Ok(())
    }
}

impl Link {
    pub(super) fn panel(
        &mut self,
        m: &mut Mesh,
        [a, b]: [u32; 2],
        other: &[u32],
        flip: bool,
    ) -> Result<()> {
        if self.entry.is_some() {
            let end = &mut self.ends[usize::from(flip)];
            if end.is_empty() {
                end.extend_from_slice(other);
            } else {
                // Both partial rims lie at a single height. Use the same
                // planar triangulator as the outer caps for concave ends.
                crate::turn::prism::planar_end(
                    m,
                    end.drain(..).chain(other.iter().copied()),
                    flip,
                )?;
            }
            return Ok(());
        }

        panel(m, [a, b], other, flip);
        Ok(())
    }
}
fn panel(m: &mut Mesh, [a, b]: [u32; 2], other: &[u32], flip: bool) {
    let mut face = |p, q| m.faces.push(if flip { [a, q, p] } else { [a, p, q] });
    face(b, *other.last().unwrap());
    for p in other.windows(2) {
        face(p[1], p[0]);
    }
}
