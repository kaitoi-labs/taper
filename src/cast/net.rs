//! One point per crossed cell and one oriented quad per crossed grid
//! edge. Check the closed vertex fans before applying Catmull-Clark.
use super::*;
use std::collections::BTreeMap;
type Quad = [u32; 4];
struct Net {
    v: Vec<Point>,
    q: Vec<Quad>,
}

impl field::Grid {
    // Face diagonals sample a connection thinner than the lattice.
    // Resolve only the corner closest to the zero set. Report the number
    // of decisions, then verify all vertex links and reject split shells.
    fn regularize(&mut self) -> Result<usize> {
        let [w, h, d] = self.size;
        let offset = [0, 1, w, w + 1, w * h, w * h + 1, w * h + w, w * h + w + 1];
        let mut changed = BTreeSet::new();
        for _ in 0..6 {
            let start = changed.len();
            for z in 0..d - 1 {
                for y in 0..h - 1 {
                    for x in 0..w - 1 {
                        let i = (z * h + y) * w + x;
                        let ids = offset.map(|k| i + k);
                        let sign = ids.map(|k| self.values[k] < 0.);
                        if sign.iter().all(|&s| s == sign[0]) {
                            continue;
                        }
                        let mut choose = None;
                        for [a, b, c, d] in [[0, 1, 2, 3], [0, 2, 4, 6], [0, 4, 1, 5]] {
                            if sign[a] == sign[d] && sign[b] == sign[c] && sign[a] != sign[b] {
                                choose = Some([a, b, c, d]);
                                break;
                            }
                        }
                        if choose.is_none() {
                            let n = sign.iter().filter(|&&s| s).count();
                            if n == 2 || n == 6 {
                                if let Some(j) =
                                    (0..4).find(|&j| sign[j] == (n == 2) && sign[7 - j] == sign[j])
                                {
                                    choose = Some([j, 7 - j, j, 7 - j])
                                }
                            }
                        }
                        if let Some(q) = choose {
                            let best = q
                                .map(|j| ids[j])
                                .into_iter()
                                .filter(|k| !changed.contains(k))
                                .min_by(|&a, &b| {
                                    self.values[a].abs().total_cmp(&self.values[b].abs())
                                })
                                .ok_or("unresolved cast cell. Decrease pitch")?;
                            let f = &mut self.values[best];
                            if f.abs() > 0.5 || changed.len() >= 2048 {
                                return Err("under-resolved cast junction. Decrease pitch".into());
                            }
                            *f = if *f < 0. { 0.02 } else { -0.02 };
                            changed.insert(best);
                        }
                    }
                }
            }
            if changed.len() == start {
                return Ok(start);
            }
        }
        Err("ambiguous cast cells. Decrease pitch".into())
    }

    pub(super) fn extract(&mut self, levels: u8, adapt: f64) -> Result<(Mesh, usize)> {
        self.resolved += self.regularize()?;
        let [w, h, d] = self.size;
        let delta = [1, w, w * h];
        let mut ids = vec![u32::MAX; self.values.len()];
        let mut net = Net {
            v: vec![],
            q: vec![],
        };
        let offsets = [0, 1, w, w + 1, w * h, w * h + 1, w * h + w, w * h + w + 1];
        let limit = mesh::MAX_TRIANGLES / (2 * 4usize.pow(levels as u32));
        for z in 0..d - 1 {
            for y in 0..h - 1 {
                for x in 0..w - 1 {
                    let i = (z * h + y) * w + x;
                    let v = offsets.map(|k| self.values[i + k]);
                    if v.iter().all(|s| *s >= 0.) || v.iter().all(|s| *s < 0.) {
                        continue;
                    }
                    let cell = [x, y, z];
                    let cap = self.rim.as_ref().and_then(|r| r.plane(cell));
                    let mut sum = [0.; 3];
                    let mut edges = 0;
                    ids[i] = net.v.len() as u32;
                    for a in 0..3 {
                        let mask = 1 << a;
                        for j in 0..8 {
                            if j & mask != 0 || (v[j] < 0.) == (v[j + mask] < 0.) {
                                continue;
                            }
                            let mut p = std::array::from_fn(|k| ((j >> k) & 1) as f64);
                            p[a] = (v[j] / (v[j] - v[j + mask])).clamp(0.001, 0.999);
                            // At a cut, normal edges only locate the plane. Mixing
                            // them into the section centroid rounds the corner.
                            if cap.map(|(axis, _)| axis) != Some(a) {
                                sum = add(sum, p);
                                edges += 1;
                            }
                            if j == 0 {
                                let u = delta[(a + 1) % 3];
                                let b = delta[(a + 2) % 3];
                                if x == 0 || y == 0 || z == 0 {
                                    return Err("cast exceeded sampling margin".into());
                                }
                                let mut q = [ids[i], ids[i - u], ids[i - u - b], ids[i - b]];
                                if v[0] >= 0. {
                                    q.swap(1, 3)
                                }
                                if q.contains(&u32::MAX) {
                                    return Err("incomplete cast cell".into());
                                }
                                net.q.push(q);
                                if net.q.len() > limit {
                                    return Err("cast exceeds triangle budget. Increase pitch or reduce subdivision".into());
                                }
                            }
                        }
                    }
                    let local = if edges == 0 {
                        [0.5; 3]
                    } else {
                        scale(sum, 1. / edges as f64)
                    };
                    let mut center = add(cell.map(|v| v as f64), local);
                    if let Some((axis, level)) = cap {
                        center[axis] = level;
                    } else if let Some(rim) = &self.rim {
                        rim.rescale(cell, &mut center);
                    }
                    net.v.push(add(self.origin, scale(center, self.step)));
                }
            }
        }
        drop(ids);
        net.check()?;
        for _ in 0..levels {
            net = net.refine()
        }
        Ok((net.surface(adapt), self.resolved))
    }
}
impl Net {
    fn split(&self, mut q: Quad, faces: &mut Vec<[u32; 3]>) {
        let [a, b, c, d] = q.map(|i| self.v[i as usize]);
        if norm2(sub(a, c)) > norm2(sub(b, d)) {
            q.rotate_left(1)
        }
        let [a, b, c, d] = q;
        faces.extend([[a, b, c], [a, c, d]]);
    }

    // The last refinement emits four children in winding order, each
    // starting at a retained corner. An edge sample belongs to both
    // parents. Keep it if either side needs it to avoid T-junctions.
    fn adaptive(&self, tolerance: f64, faces: &mut Vec<[u32; 3]>) {
        let pos = |i: u32| self.v[i as usize];
        let mut keep = vec![false; self.v.len()];
        for block in self.q.as_chunks::<4>().0 {
            let [a, b, c, d]: [Point; 4] = std::array::from_fn(|i| pos(block[i][0]));
            let n = cross(sub(c, a), sub(d, b));
            let len = norm2(n).sqrt();
            let o = pos(block[0][2]);
            let mut low = 0_f64;
            let mut high = 0_f64;
            let mut safe = len > 0.;
            for i in 0..4 {
                let [p, m, _, r] = block[i].map(pos);
                let q = pos(block[(i + 1) % 4][0]);
                // Require a convex projected corner and a visible centre.
                let prev = pos(block[(i + 3) % 4][0]);
                for v in [
                    cross(sub(m, p), sub(r, p)),
                    cross(sub(q, p), sub(prev, p)),
                    cross(sub(q, p), sub(o, p)),
                    cross(sub(m, p), sub(o, p)),
                    cross(sub(q, m), sub(o, m)),
                ] {
                    safe &= dot(v, n) > 0.9 * len * norm2(v).sqrt();
                }
                for point in [p, m] {
                    let h = dot(sub(point, o), n);
                    low = low.min(h);
                    high = high.max(h);
                }
                let edge = sub(q, p);
                let t = dot(sub(m, p), edge) / norm2(edge);
                if !(0.15..0.85).contains(&t)
                    || norm2(sub(sub(m, p), scale(edge, t))) > tolerance * tolerance
                {
                    keep[block[i][1] as usize] = true;
                }
            }
            if !safe || high - low > tolerance * len {
                for q in block {
                    keep[q[1] as usize] = true
                }
            }
        }
        for block in self.q.as_chunks::<4>().0 {
            let corners: Quad = std::array::from_fn(|i| block[i][0]);
            let count = block.iter().filter(|q| keep[q[1] as usize]).count();
            if count == 0 {
                self.split(corners, faces);
            } else if count == 4 {
                for &q in block {
                    self.split(q, faces)
                }
            } else {
                for i in 0..4 {
                    let [a, m, o, _] = block[i];
                    let b = corners[(i + 1) % 4];
                    if keep[m as usize] {
                        faces.extend([[a, m, o], [m, b, o]]);
                    } else {
                        faces.push([a, b, o])
                    }
                }
            }
        }
    }

    fn surface(self, adapt: f64) -> Mesh {
        let mut faces = Vec::with_capacity(self.q.len() * 2);
        if adapt == 0. {
            for &q in &self.q {
                self.split(q, &mut faces)
            }
            return Mesh {
                vertices: self.v,
                faces,
            };
        }
        self.adaptive(adapt, &mut faces);
        // Drop unused refinement points before measuring or writing.
        let mut ids = vec![u32::MAX; self.v.len()];
        let mut vertices = vec![];
        for i in faces.iter_mut().flatten() {
            let id = &mut ids[*i as usize];
            if *id == u32::MAX {
                *id = vertices.len() as u32;
                vertices.push(self.v[*i as usize]);
            }
            *i = *id;
        }
        Mesh { vertices, faces }
    }

    fn check(&self) -> Result<()> {
        if self.v.is_empty() {
            return Err("empty casting. Check the inputs and decrease pitch".into());
        }
        let mut fans = vec![Vec::new(); self.v.len()];
        for q in &self.q {
            for i in 0..4 {
                fans[q[i] as usize].push((q[(i + 1) % 4], q[(i + 3) % 4]))
            }
        }
        let mut stack = vec![0];
        let mut n = 0;
        while let Some(i) = stack.pop() {
            let fan = &mut fans[i as usize];
            if fan.is_empty() {
                continue;
            }
            n += 1;
            let start = fan[0].0;
            let mut curr = start;
            loop {
                let mut next = fan.iter().enumerate().filter(|(_, e)| e.0 == curr);
                let j = next.next().map(|x| x.0);
                if j.is_none() || next.next().is_some() {
                    return Err("ambiguous cast edge. Decrease pitch or increase clearance".into());
                }
                curr = fan.swap_remove(j.unwrap()).1;
                stack.push(curr);
                if curr == start {
                    break;
                }
            }
            if !fan.is_empty() {
                return Err("pinched cast vertex. Change pitch or clearance".into());
            }
        }
        if n != self.v.len() {
            let p = self.v[fans.iter().position(|f| !f.is_empty()).unwrap()];
            return Err(format!("cast needs one connected shell. {} of {} vertices lie outside the first shell, starting near ({:.2}, {:.2}, {:.2}) mm. Check gaps, trapped cavities and pitch", self.v.len()-n,self.v.len(),p[0],p[1],p[2]));
        }
        Ok(())
    }

    fn refine(self) -> Self {
        let n = self.v.len();
        let mut points = vec![[0.; 3]; n];
        let mut counts = vec![0.; n];
        let mut edges = BTreeMap::new();
        let mut quads = Vec::with_capacity(self.q.len() * 4);
        for q in self.q {
            let p = q.map(|v| self.v[v as usize]);
            let face = scale(add(add(p[0], p[2]), add(p[1], p[3])), 0.25);
            let center = points.len() as u32;
            points.push(face);
            let mut mid = [0; 4];
            for j in 0..4 {
                let a = q[j];
                let b = q[(j + 1) % 4];
                let i = a as usize;
                let ends = add(p[j], p[(j + 1) % 4]);
                counts[i] += 1.;
                points[i] = add(points[i], add(ends, face));
                let key = (a.min(b), a.max(b));
                let idx = *edges.entry(key).or_insert_with(|| {
                    points.push(scale(ends, 0.25));
                    (points.len() - 1) as u32
                });
                points[idx as usize] = add(points[idx as usize], scale(face, 0.25));
                mid[j] = idx;
            }
            for i in 0..4 {
                quads.push([q[i], mid[i], center, mid[(i + 3) % 4]])
            }
        }
        for (i, &v) in self.v.iter().enumerate() {
            let k = counts[i];
            points[i] = add(scale(points[i], 1. / (k * k)), scale(v, (k - 3.) / k));
        }
        Self {
            v: points,
            q: quads,
        }
    }
}
