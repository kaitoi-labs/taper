//! Close the rings left by neighboring layers. A planar cap may have holes.
use super::*;
use crate::mesh::{quad, Mesh, Sampling};
mod adjacency;
mod collar;
mod perforated;

const MAX_CAP_VERTICES: usize = 4096;

pub(super) enum Alignment<'a> {
    Panel(&'a Panel, V, bool),
    Seats(&'a [Seat]),
}
mod seat;
pub(crate) use seat::Seat;
impl Edge {
    pub(super) fn demand(self, scale: V) -> f64 {
        if self.angle == 0. {
            let [x, y] = sub(xy(self.a), xy(self.b));
            return norm([x * scale[0], y * scale[1]]);
        }
        self.angle.abs() * norm(sub(xy(self.a), self.center)) * scale[0].max(scale[1])
    }
}

pub(super) fn contains(rim: &Ring, [x, y]: V) -> bool {
    // Use one coordinate per shared vertex. Independently computed
    // endpoints can straddle a horizontal test ray by one ULP.
    rim.iter()
        .zip(rim.iter().cycle().skip(1))
        .filter(|(e, next)| {
            let ([u, v], [s, t]) = (xy(e.a), xy(next.a));
            if (v > y) == (t > y) {
                return false;
            }
            let cut = if e.angle == 0. {
                u + (y - v) * (s - u) / (t - v)
            } else {
                // A quarter-circle or smaller within a single quadrant.
                let [cx, cy] = e.center;
                let d = u - cx;
                let h = v - cy;
                cx + (d * d + h * h - (y - cy) * (y - cy))
                    .max(0.)
                    .sqrt()
                    .copysign(d + (s - cx))
            };
            x < cut
        })
        .count()
        % 2
        == 1
}
pub(super) fn loops(edges: Ring) -> Result<Vec<Ring>> {
    let mut next = BTreeMap::new();
    let mut fork = BTreeMap::new();
    for e in edges {
        if let Some(other) = next.insert(key(e.a), e) {
            if e.angle == 0.
                || other.angle == 0.
                || e.center == other.center
                || fork.insert(key(e.a), other).is_some()
            {
                return Err(format!("branched prism cap near ({:.4}, {:.4}, {:.4}) mm. Leave a clear gap or overlap the cuts instead of touching at a point", e.a[0],e.a[1],e.a[2]));
            }
        }
    }
    let mut loops = vec![];
    while let Some(&start) = next.keys().find(|v| !fork.contains_key(*v)) {
        let mut edge = next.remove(&start).unwrap();
        let mut ring = vec![edge];
        while start != key(edge.b) {
            let end = key(edge.b);
            let mut e = next.remove(&end).ok_or("open prism cap")?;
            if let Some(mut other) = fork.remove(&end) {
                // A shoulder may end in a cusp where two circles touch.
                // Switch curves there. The vertex fan still has to close.
                if edge.center == e.center {
                    std::mem::swap(&mut e, &mut other);
                }
                next.insert(end, other);
            }
            ring.push(e);
            edge = e;
        }
        loops.push(ring);
    }
    if !next.is_empty() || !fork.is_empty() {
        return Err("ambiguous prism cap".into());
    }
    Ok(loops)
}
pub(super) fn close(body: &mut Boundary, edges: Ring, up: bool) -> Result<()> {
    let mut regions = vec![];
    let mut holes = vec![];
    for ring in loops(edges)? {
        let area = ring.iter().map(|e| e.area()).sum::<f64>();
        if area.abs() < 1e-12 {
            return Err("collapsed prism cap".into());
        }
        if area > 0. {
            regions.push((area, vec![ring]));
        } else {
            holes.push(ring);
        }
    }
    regions.sort_by(|a, b| a.0.total_cmp(&b.0));
    for ring in holes {
        let (_, group) = regions
            .iter_mut()
            .find(|(_, g)| contains(&g[0], xy(ring[0].a)))
            .ok_or("unowned prism opening")?;
        group.push(ring);
    }
    for (_, mut rings) in regions {
        if !up {
            for r in &mut rings {
                r.reverse();
                for e in r {
                    *e = e.rev();
                }
            }
        }
        body.faces.push(Face {
            bend: None,
            cap: Some(up),
            rings,
        });
    }
    Ok(())
}

impl Boundary {
    // Share a grid when disks are close enough that independent chords
    // might cross. Otherwise let each concentric arc use its own radius.
    fn coupled_scales(&self) -> Vec<(V, f64, bool)> {
        let mut circles = Vec::<(V, f64)>::new();
        for e in self
            .faces
            .iter()
            .flat_map(|f| f.rings.iter().flatten())
            .filter(|e| e.angle != 0.)
        {
            let r = norm(sub(xy(e.a), e.center));
            if !circles
                .iter()
                .any(|(p, s)| *p == e.center && (r - s).abs() < EPS)
            {
                circles.push((e.center, r))
            }
        }
        self.scales
            .iter()
            .copied()
            .filter(|&(p, _, refine)| {
                refine
                    || circles.iter().filter(|(c, _)| *c == p).any(|&(c, r)| {
                        circles.iter().any(|&(q, s)| {
                            let d = norm(sub(c, q));
                            (c != q || s != r)
                                && d <= r + s + EPS
                                && (r - s).abs() - d <= r.max(s) * (1. - (TAU / 24.).cos()) + EPS
                        })
                    })
            })
            .collect()
    }

    pub(crate) fn extrusion(
        &self,
        quality: crate::mesh::Resolution,
        compact: bool,
        layout: Sampling,
    ) -> Result<Mesh> {
        let mode = matches!(layout, Sampling::Assembly | Sampling::Detail).then_some(layout);
        if compact {
            self.grouped_mesh(quality, mode)
        } else {
            self.sample_faces(
                quality,
                false,
                mode,
                layout == Sampling::Contour,
                None,
                self.faces.iter().map(|f| (f, &f.rings)),
            )
        }
    }
    // Replacing a cylindrical sector by chords loses a fraction
    // 1 - sinc(step) <= step²/6 of that sector. Sum absolute losses
    // so a bore cannot hide an undersampled outer corner or vice versa.
    fn arc_floor(&self) -> Result<usize> {
        let mut sectors = 0.;
        for face in self.faces.iter().filter(|f| f.cap.is_none()) {
            let arc = face.rings[0][0];
            if arc.angle != 0. {
                let h = face.rings[0][face.upper()].a[2] - arc.a[2];
                let v = sub(xy(arc.a), arc.center);
                sectors += 0.5 * h.abs() * arc.angle.abs() * dot(v, v);
            }
        }
        let budget = if self.rounding.is_some() {
            0.0024
        } else {
            0.0048
        };
        let n = (TAU * (sectors / (6. * budget * self.volume)).sqrt()).ceil();
        if n > 512. {
            return Err("extrusion volume target requires more than 512 segments".into());
        }
        Ok((n as usize).next_multiple_of(4))
    }
    pub(super) fn grouped_mesh(
        &self,
        quality: crate::mesh::Resolution,
        mode: Option<Sampling>,
    ) -> Result<Mesh> {
        let shapes = self.grouped(true)?;
        self.sample_faces(
            quality,
            true,
            mode,
            mode == Some(Sampling::Contour),
            None,
            shapes.iter().map(|(i, r)| (&self.faces[*i], r)),
        )
    }
    pub(crate) fn mesh(&self, quality: crate::mesh::Resolution) -> Result<Mesh> {
        self.extrusion(quality, false, Sampling::Shared)
    }
    pub(super) fn sample_faces<'a>(
        &'a self,
        quality: crate::mesh::Resolution,
        compact: bool,
        mode: Option<Sampling>,
        bands: bool,
        alignment: Option<Alignment<'_>>,
        faces: impl Iterator<Item = (&'a Face, &'a Vec<Ring>)>,
    ) -> Result<Mesh> {
        // At an internal tangency, identical spacing would overlap
        // the first chords. Bisect only the end intervals of the outer
        // arc, retaining every shared ray between them.
        let (panel, seats) = match alignment {
            Some(Alignment::Panel(p, scale, regular)) => (Some((p, scale, regular)), &[][..]),
            Some(Alignment::Seats(seats)) => (None, seats),
            None => (None, &[][..]),
        };
        let support = mode == Some(Sampling::Contour);
        let scales = (support && compact).then(|| self.coupled_scales());
        let scales = scales.as_ref().unwrap_or(&self.scales);
        let independent_grid = mode.map(|m| {
            if matches!(m, Sampling::Contour | Sampling::Compact) {
                2
            } else {
                4
            }
        });
        let floor = if matches!(mode, Some(Sampling::Assembly | Sampling::Detail)) {
            self.arc_floor()?
        } else {
            0
        };
        let (rim, profile) = self.rim_grid(quality)?;
        let (stock, bore) = if rim > 0 {
            self.coupling(scales, quality.chord.unwrap())
        } else {
            (None, 0.)
        };
        let pattern = self.tools.len() > MAX_TOOLS;
        let samples = |e: Edge| {
            let grid = scales
                .iter()
                .find(|(p, _, _)| e.angle != 0. && *p == e.center);
            let (n, refine) = match grid {
                // The center bore shares the stock axis, but its wall is
                // independent. Use the same chord tolerance as its peers.
                Some(&([0., 0.], _, false)) if pattern => {
                    (quality.for_radius(norm(xy(e.a))), false)
                }
                Some(&(p, _, false)) if seats.iter().any(|s| s.center == p) => {
                    (quality.radial, false)
                }
                Some(&(_, r, b)) => (quality.for_radius(r), b),
                None if e.angle != 0. => (
                    independent_grid.map_or(quality.radial, |grid| {
                        quality.for_grid(norm(sub(xy(e.a), e.center)), grid)
                    }),
                    false,
                ),
                None => (quality.radial, false),
            };
            let intervals = panel.map_or(0, |(_, scale, _)| e.demand(scale).ceil() as usize);
            let n = if rim == 0 || e.angle == 0. {
                n
            } else if e.center == [0.; 2] && norm(xy(e.a)) <= bore {
                quality.for_radius(bore)
            } else if e.center == [0.; 2] || grid.is_some_and(|v| Some(v.1) == stock) {
                n.max(rim)
            } else {
                n
            };
            let end = 2 * e.steps(n.max(floor)).max(intervals);
            (0..=end)
                .filter(move |&i| i % 2 == 0 || refine && (i == 1 || i + 1 == end))
                .map(move |i| (i, end))
        };
        let columns = |e: Edge| {
            let ts = e.fractions(seats);
            let n = ts.len().saturating_sub(1);
            ts.into_iter()
                .enumerate()
                .map(move |(i, t)| (i, n, Some(t)))
                .chain(
                    samples(e)
                        .take(if n == 0 { usize::MAX } else { 0 })
                        .map(|(i, n)| (i, n, None)),
                )
        };
        let mut mesh = Mesh::default();
        let mut index = BTreeMap::new();
        let mut vertex = |m: &mut Mesh, p: Point| {
            let id = key(p);
            *index.entry(id).or_insert_with(|| {
                // Resolve trigonometric ties on the existing weld grid so native
                // and WebAssembly choose the same supports in symmetric patterns.
                m.vertices.push(if pattern {
                    id.map(|v| v as f64 / KEY_SCALE)
                } else {
                    p
                });
                m.vertices.len() as u32 - 1
            })
        };
        for (face, outlines) in faces {
            if self.rounding.is_some_and(|r| r.replaces(face)) {
                continue;
            }
            let first = face.rings[0][0];
            if face.cap.is_some() || (compact && first.angle == 0.) {
                let (axes, up) = if let Some(up) = face.cap {
                    ([0, 1], up)
                } else {
                    // Project a vertical plane along its wider coordinate.
                    let [x, y] = sub(xy(first.b), xy(first.a));
                    let axis = usize::from(y.abs() > x.abs());
                    ([axis, 2], first.b[axis] > first.a[axis])
                };
                // A four-sided patch needs no interior ear clipping. Keep
                // its parameter lines so opposite strips pair into quads.
                if panel.is_some_and(|(p, _, regular)| regular && p.follows(first.a[2])) {
                    let b = outlines[0][1];
                    let nx = samples(first).count() - 1;
                    let ny = samples(b).count() - 1;
                    if nx.saturating_mul(ny) > crate::mesh::MAX_TRIANGLES / 2 {
                        return Err("panel grid exceeds triangle limit".into());
                    }
                    let mut last = vec![];
                    for j in 0..=ny {
                        let offset = b.sample(j, ny);
                        let row: Vec<_> = (0..=nx)
                            .map(|i| {
                                let x = first.sample(i, nx);
                                vertex(
                                    &mut mesh,
                                    std::array::from_fn(|k| x[k] + (offset[k] - b.a[k])),
                                )
                            })
                            .collect();
                        for (a, b) in last.windows(2).zip(row.windows(2)) {
                            mesh.faces.extend([[a[0], a[1], b[1]], [a[0], b[1], b[0]]])
                        }
                        last = row;
                    }
                    continue;
                }
                let mut rings = vec![];
                for wire in outlines {
                    let mut ids = vec![];
                    for &e in wire {
                        for (i, steps, t) in columns(e).take_while(|&(i, n, _)| i < n) {
                            ids.push(vertex(
                                &mut mesh,
                                t.map_or_else(|| e.sample(i, steps), |t| e.at(t)),
                            ));
                        }
                    }
                    if !up {
                        ids.reverse()
                    }
                    rings.push(ids);
                }
                let center = face.rings[0][0].center;
                let concentric = rings.len() == 2
                    && face
                        .rings
                        .iter()
                        .flatten()
                        .all(|e| e.angle != 0. && e.center == center);
                if concentric && rings[0].len() == rings[1].len() {
                    // Complete concentric openings share the same angular
                    // knots. Join equal rays instead of clipping thin ears.
                    let [a, b] = [&rings[0], &rings[1]];
                    let n = a.len();
                    let point = |id: u32| xy(mesh.vertices[id as usize]);
                    let dist = |id: u32| norm(sub(point(id), point(a[0])));
                    let k = (0..n)
                        .min_by(|&i, &j| dist(b[i]).total_cmp(&dist(b[j])))
                        .unwrap();
                    for i in 0..n {
                        let j = (i + 1) % n;
                        let x = b[(k + n - i) % n];
                        let y = b[(k + n - j) % n];
                        let pair = [[a[i], a[j], y], [a[i], y, x]];
                        if !pair.iter().all(|tri| stable(tri.map(point))) {
                            return Err("insufficient precision for an annular prism face".into());
                        }
                        mesh.faces
                            .extend(pair.map(|[a, b, c]| if up { [a, b, c] } else { [c, b, a] }));
                    }
                } else {
                    if bands
                        && !concentric
                        && face.cap.is_some()
                        && rings.len() > 1
                        && collar::add(&mut mesh, &rings, up, support)
                    {
                        continue;
                    }
                    let dense = face.cap.is_some()
                        && rings.len() > 1
                        && rings.iter().map(Vec::len).sum::<usize>() > MAX_CAP_VERTICES;
                    if dense {
                        perforated::bridge(&mut mesh, &mut rings, outlines, up)?;
                    }
                    let perforated = pattern || dense;
                    let base = mesh.faces.len();
                    triangulate(&mut mesh, rings, up, axes)?;
                    // A locally valid ear can collapse when STL rounds its
                    // translated vertices. Improve thin caps before placement.
                    if face.cap.is_some()
                        && (perforated
                            || independent_grid.is_some()
                            || !seats.is_empty()
                            || mesh.faces[base..].iter().any(|ids| {
                                let [a, b, c] = ids.map(|i| xy(mesh.vertices[i as usize]));
                                let (u, v) = (sub(b, a), sub(c, a));
                                cross(u, v).abs() <= 1e-5 * (dot(u, u) + dot(v, v))
                            }))
                    {
                        finish_cap(&mut mesh, base, up, support);
                        if (!seats.is_empty()
                            || mode == Some(Sampling::Assembly)
                            || perforated && mode.is_none())
                            && panel.is_none()
                        {
                            balance_cap(&mut mesh, base, up);
                        }
                        if !seats.is_empty() || mode == Some(Sampling::Detail) {
                            // One pass at a mean ratio of 0.5. Shorter rim
                            // chords otherwise leave long fans across the cap.
                            let count = mesh.faces.len() - base;
                            // Contact caps already had an aspect-ratio pass. Limit
                            // secondary supports to the longest remaining slivers.
                            let extra = if seats.is_empty() {
                                count
                            } else {
                                let divisor = if seats.iter().any(|s| !s.angles.is_empty()) {
                                    2
                                } else {
                                    3
                                };
                                (count / divisor).min(512)
                            };
                            let limit = (mesh.faces.len() + extra).min(crate::mesh::MAX_TRIANGLES);
                            self::support(&mut mesh, base, up, Some((limit, 4. * 3f64.sqrt())));
                        }
                    }
                }
            } else {
                let wire = &face.rings[0];
                let k = face.upper();
                let sides = [wire[0], wire[k].rev()];
                if let Some(band) = face.bend.as_deref() {
                    if wire.len() != 4 {
                        return Err("unexpected split on the curved rim".into());
                    }
                    band.strip(
                        &profile,
                        sides[0],
                        samples(sides[0]),
                        &mut mesh,
                        &mut vertex,
                    )?;
                    continue;
                }
                let mut left = vec![vertex(&mut mesh, wire[0].a)];
                left.extend(wire[k + 1..].iter().rev().map(|e| vertex(&mut mesh, e.a)));
                for (i, count, t) in columns(sides[0]).skip(1) {
                    let at = |e: Edge| t.map_or_else(|| e.sample(i, count), |t| e.at(t));
                    let mut right = vec![vertex(&mut mesh, at(sides[0]))];
                    if i == count {
                        right.extend(wire[1..k].iter().map(|e| vertex(&mut mesh, e.b)));
                    } else {
                        right.push(vertex(&mut mesh, at(sides[1])));
                    }
                    let (mut a, mut b) = (0, 0);
                    let height = |id: u32| mesh.vertices[id as usize][2];
                    while a + 1 < left.len() || b + 1 < right.len() {
                        let (x, y) = (left[a], right[b]);
                        let end = if b + 1 < right.len()
                            && (a + 1 == left.len() || height(right[b + 1]) <= height(left[a + 1]))
                        {
                            b += 1;
                            right[b]
                        } else {
                            a += 1;
                            left[a]
                        };
                        mesh.faces.push([x, y, end]);
                    }
                    left = right;
                }
            }
            if mesh.faces.len() > 1_000_000 {
                return Err("prism mesh budget exceeded".into());
            }
        }
        if let Some(round) = self.rounding {
            let budget = if floor > 0 {
                self.volume * 0.5
            } else {
                self.volume
            };
            round.append(
                &mut mesh,
                quality,
                budget,
                mode == Some(Sampling::Assembly),
                vertex,
            )?;
        }
        Ok(mesh)
    }
}
fn ratio([a, b, c]: [V; 3]) -> f64 {
    let sq = |u, v| {
        let d = sub(u, v);
        dot(d, d)
    };
    side(a, b, c) / (sq(a, b) + sq(b, c) + sq(c, a))
}

// Reduce the loop fourfold per strip. Pair each spoke with the closest
// column by index, so even a remainder leaves no gaps. The radial step
// is about two rim pitches on a circle, limited at the inner rings.
fn inset_rings(m: &mut Mesh, fan: &[[u32; 3]], up: bool, outline: bool) {
    let center = fan[0][0];
    let mut ring: Vec<_> = fan.iter().map(|f| f[if up { 1 } else { 2 }]).collect();
    let emit =
        |m: &mut Mesh, [a, b, c]: [u32; 3]| m.faces.push(if up { [a, b, c] } else { [c, b, a] });
    while ring.len() > 11 {
        let size = ring.len();
        // Keep more columns on the last turn of a scalloped outline.
        // Center each over its two neighbors to ease the transition.
        let last = outline && size <= 3 * 11;
        let width = size.div_ceil(if last { 3 } else { 4 });
        // Keep the product wide even when targeting a 32-bit guest.
        let column = |i: usize| (i as u64 * size as u64 / width as u64) as usize;
        let mut inner = Vec::with_capacity(width);
        let pitch = if outline {
            2. * std::f64::consts::TAU
        } else {
            12.
        };
        let t = (pitch / size as f64).min(0.6);
        for i in 0..width {
            let j = column(i);
            let a = if last {
                let p = m.vertices[ring[(j + size - 1) % size] as usize];
                let q = m.vertices[ring[(j + 1) % size] as usize];
                std::array::from_fn(|k| (p[k] + q[k]) * 0.5)
            } else {
                m.vertices[ring[j] as usize]
            };
            inner.push(m.vertices.len() as u32);
            m.vertices.push(std::array::from_fn(|k| {
                a[k] + t * (m.vertices[center as usize][k] - a[k])
            }));
        }
        for i in 0..width {
            let lo = column(i);
            let hi = column(i + 1);
            let mid = (lo + hi) / 2;
            let a = inner[i];
            let b = inner[(i + 1) % width];
            emit(m, [ring[mid], b, a]);
            for j in lo..hi {
                emit(
                    m,
                    [ring[j], ring[(j + 1) % size], if j < mid { a } else { b }],
                );
            }
        }
        ring = inner;
    }
    for (i, &v) in ring.iter().enumerate() {
        emit(m, [v, ring[(i + 1) % ring.len()], center]);
    }
}

fn slivers(m: &Mesh, start: usize, limit: f64) -> usize {
    m.faces[start..]
        .iter()
        .filter(|f| ratio(f.map(|i| xy(m.vertices[i as usize]))).abs() * 2. * 3f64.sqrt() < limit)
        .count()
}

#[derive(Clone, Copy)]
pub(crate) enum Fan {
    Outline,
    FixedLoft,
    Adaptive,
}

// A wide horizontal loft end may strand hundreds of spokes on one vertex.
// Keep the rim fixed and try progressively sparser rings toward the center.
// A concave or uneven rim can invert a strip. Reject the whole trial then.
pub(crate) fn refine_fan(m: &mut Mesh, start: usize, up: bool, mode: Fan) {
    let outline = matches!(mode, Fan::Outline);
    let count = m.faces.len() - start;
    if count < 3 {
        return;
    }
    let before = slivers(m, start, 0.05);
    let fan = m.faces[start..].to_vec();
    let n = m.vertices.len();
    let can_split = (!matches!(mode, Fan::Adaptive) || before * 4 >= count)
        && m.faces.len() + count <= crate::mesh::MAX_TRIANGLES;
    if can_split {
        m.faces.truncate(start);
        inset_rings(m, &fan, up, outline);
        let valid = m.faces[start..].iter().all(|&[a, b, c]| {
            let ids = if up { [a, b, c] } else { [c, b, a] };
            stable(ids.map(|i| xy(m.vertices[i as usize])))
        });
        if valid && outline {
            // A triangle with any corner below ten degrees cannot reach
            // a normalized area of 0.325, even with its other sides equal.
            // Also check the corners of any quad the writer can recover.
            if slivers(m, start, 0.30) == 0
                && m.faces[start..]
                    .windows(2)
                    .all(|pair| quad::cell(m, pair).is_none_or(|q| !quad::sharp(m, q)))
            {
                return;
            }
        } else if valid {
            if slivers(m, start, 0.05) > 0 {
                improve(&mut m.faces[start..], |i| xy(m.vertices[i as usize]), up);
            }
            let after = slivers(m, start, 0.05);
            // An uneven section may keep a few thin faces on its rim.
            // For fixed counts accept only a clean ring or a strict improvement.
            if after == 0 || matches!(mode, Fan::FixedLoft) && after < before {
                return;
            }
        }
        m.vertices.truncate(n);
        m.faces.truncate(start);
        m.faces.extend_from_slice(&fan);
    }
    if outline {
        return;
    }
    order(
        &mut m.faces[start..],
        |i| xy(m.vertices[i as usize]),
        up,
        true,
    );
    if can_split {
        support(m, start, up, None)
    }
    let after = slivers(m, start, 0.05);
    if after > before || (after == before && m.vertices.len() > n) {
        m.vertices.truncate(n);
        m.faces.truncate(start);
        m.faces.extend(fan);
    }
}

pub(super) fn finish_cap(m: &mut Mesh, start: usize, up: bool, refine: bool) {
    improve(&mut m.faces[start..], |i| xy(m.vertices[i as usize]), up);
    if refine {
        support(m, start, up, None)
    }
}
pub(crate) enum Spacing<'a> {
    Plate { rim: &'a [bool], light: bool },
    // Local ends have boundary vertices first.
    End { boundary: usize },
    Open { boundary: usize },
}

// Settle one orientation of the horizontal patches after spacing their
// straight boundaries. Only free interior sites move, and only in XY.
pub(crate) fn space_cap(
    m: &mut Mesh,
    start: usize,
    up: bool,
    limit: usize,
    spacing: Spacing,
) -> Option<()> {
    let legal = |m: &Mesh| {
        m.faces[start..].iter().all(|f| {
            let [a, b, c] = f.map(|id| xy(m.vertices[id as usize]));
            stable(if up { [a, b, c] } else { [c, b, a] })
        })
    };
    if !legal(m) {
        return None;
    }
    let sort = |m: &mut Mesh| {
        order(
            &mut m.faces[start..],
            |i| xy(m.vertices[i as usize]),
            up,
            true,
        )
    };
    sort(m);
    // Longest edge insertion followed by damped neighbor averaging.
    // Bound the work and reject folds at either delivery scale.
    let (rounds, threshold) = match spacing {
        Spacing::Plate { light: true, .. } => (2, 9.),
        Spacing::Plate { .. } => (3, 7.),
        Spacing::End { .. } => (6, 7.),
        Spacing::Open { .. } => (6, 9.),
    };
    for _ in 0..rounds {
        let old = m.faces.len();
        split_slivers(m, start, up, Some((limit, threshold)), false);
        let mut sum = vec![([0., 0.], 0.); m.vertices.len()];
        for _ in 0..4 {
            sum.fill(([0., 0.], 0.));
            for tri in &m.faces[start..] {
                for k in 0..3 {
                    let a = tri[k] as usize;
                    if match spacing {
                        Spacing::Plate { rim, .. } => rim.get(a) == Some(&true),
                        Spacing::End { boundary } | Spacing::Open { boundary } => a < boundary,
                    } {
                        continue;
                    }
                    let p = m.vertices[tri[(k + 1) % 3] as usize];
                    sum[a].0[0] += p[0];
                    sum[a].0[1] += p[1];
                    sum[a].1 += 1.;
                }
            }
            for (p, (xy, n)) in m.vertices.iter_mut().zip(&mut sum) {
                let [x, y] = *xy;
                let n = *n;
                *xy = [p[0], p[1]];
                if n > 0. {
                    p[0] = (p[0] + x / n) * 0.5;
                    p[1] = (p[1] + y / n) * 0.5;
                }
            }
            if !legal(m) {
                // A short edge beside a long one can fold during averaging.
                // Keep the last sound positions. Plate trials remain all-or-nothing.
                if matches!(spacing, Spacing::Plate { .. }) {
                    return None;
                }
                for (p, (xy, _)) in m.vertices.iter_mut().zip(&sum) {
                    p[..2].copy_from_slice(xy);
                }
                if !legal(m) {
                    return None;
                }
                break;
            }
        }
        sort(m);
        if old == m.faces.len() {
            break;
        }
    }
    Some(())
}
// A planar cap can have long fans even after local diagonal exchanges.
// Spend a few interior vertices only when they remove more slivers than
// they cost in new faces. Leave the shared perimeter and hole loops fixed.
fn balance_cap(m: &mut Mesh, start: usize, up: bool) {
    let n = m.faces.len() - start;
    if !(32..=4096).contains(&n) || m.faces.len() + n / 5 > crate::mesh::MAX_TRIANGLES {
        return;
    }
    let before = slivers(m, start, 0.05);
    if before == 0 {
        return;
    }
    let poor = slivers(m, start, 0.12);
    let saved = m.faces[start..].to_vec();
    let vertices = m.vertices.len();
    order(
        &mut m.faces[start..],
        |i| xy(m.vertices[i as usize]),
        up,
        true,
    );
    let budget = (n / 5).min(poor - 1);
    // Give each new vertex room to improve its neighborhood before
    // spending more of the budget.
    for pass in 1..=3 {
        let old = m.faces.len();
        support(
            m,
            start,
            up,
            Some((
                start + n + (2 * budget.div_ceil(6) * pass).min(budget),
                19. * 3f64.sqrt(),
            )),
        );
        if old == m.faces.len() {
            break;
        }
    }
    if slivers(m, start, 0.05) >= before
        || slivers(m, start, 0.12) + (m.faces.len() - start - n) >= poor
    {
        m.faces.truncate(start);
        m.faces.extend(saved);
        m.vertices.truncate(vertices);
    }
}
// Split the longest internal diagonal of a sliver with its neighbor.
// Keep all perimeter vertices and edges fixed.
fn support(m: &mut Mesh, start: usize, up: bool, plan: Option<(usize, f64)>) {
    split_slivers(m, start, up, plan, true)
}
fn split_slivers(m: &mut Mesh, start: usize, up: bool, plan: Option<(usize, f64)>, bias: bool) {
    let (limit, scale) = plan.unwrap_or((usize::MAX, 90.));
    let end = m.faces.len();
    let adaptive = plan.is_some();
    let length = |a, b| {
        let v = sub(a, b);
        dot(v, v)
    };
    // Only slivers can request an edge split. Measure each triangle once
    // and keep input order for equal lengths, including at a shared edge.
    let mut candidates = Vec::new();
    for (i, &t) in m.faces.iter().enumerate().skip(start) {
        let [a, b, c] = t.map(|j| xy(m.vertices[j as usize]));
        let lens = [length(a, b), length(b, c), length(c, a)];
        if side(a, b, c).abs() * scale < lens.iter().sum() {
            let k = (0..3).max_by(|&x, &y| lens[x].total_cmp(&lens[y])).unwrap();
            candidates.push((i, k, lens[k]));
        }
    }
    if candidates.is_empty() {
        return;
    }
    if adaptive {
        candidates.sort_by(|a, b| b.2.total_cmp(&a.2));
    }
    let mut edges = std::collections::HashMap::with_capacity(3 * (end - start));
    for (i, &[a, b, c]) in m.faces.iter().enumerate().skip(start) {
        for [x, y, z] in [[a, b, c], [b, c, a], [c, a, b]] {
            edges.insert((x, y), (i, z));
        }
    }
    let mut used = vec![false; end - start];
    let prior = m.vertices.len();
    for (i, k, _) in candidates {
        if m.faces.len() + 2 > limit {
            break;
        }
        if used[i - start] {
            continue;
        }
        let mut t = m.faces[i];
        t.rotate_left(k);
        let [x, y, z] = t;
        if let Some((j, w)) = edges.remove(&(y, x)) {
            if used[j - start] {
                continue;
            }
            // Bias toward the close pair, where the fan opens out.
            let a = m.vertices[x as usize];
            let b = m.vertices[y as usize];
            let t = if !adaptive || !bias {
                0.5
            } else if length(xy(a), xy(m.vertices[z as usize]))
                < length(xy(b), xy(m.vertices[z as usize]))
            {
                0.25
            } else {
                0.75
            };
            let pt = std::array::from_fn(|k| a[k] * (1. - t) + b[k] * t);
            // Reject nearby sites in the same batch. Reorder the edges before
            // proposing the next batch so a fan cannot absorb every split.
            if adaptive
                && m.vertices[prior..]
                    .iter()
                    .any(|p| length(xy(*p), xy(pt)) < 0.08 * length(xy(a), xy(b)))
            {
                continue;
            }
            let v = m.vertices.len() as u32;
            let tris = [[x, v, z], [v, y, z], [y, v, w], [v, x, w]];
            if !tris.iter().all(|&ids| {
                let [a, b, c] = ids.map(|u| xy(if u == v { pt } else { m.vertices[u as usize] }));
                stable(if up { [a, b, c] } else { [c, b, a] })
            }) {
                continue;
            }
            used[i - start] = true;
            used[j - start] = true;
            m.vertices.push(pt);
            m.faces[i] = tris[0];
            m.faces[j] = tris[2];
            m.faces.extend([tris[1], tris[3]]);
        }
    }
    if m.faces.len() > end {
        if adaptive {
            order(
                &mut m.faces[start..],
                |i| xy(m.vertices[i as usize]),
                up,
                true,
            );
        }
        improve(&mut m.faces[start..], |i| xy(m.vertices[i as usize]), up)
    }
}
fn side(a: V, b: V, c: V) -> f64 {
    cross(sub(b, a), sub(c, a))
}
pub(super) fn stable([a, b, c]: [V; 3]) -> bool {
    [1., 0.001].into_iter().all(|s| {
        let pack = |p: V| p.map(|v| (v * s) as f32 as f64);
        side(pack(a), pack(b), pack(c)) > 0.
    })
}
// Restrict diagonal exchanges to one planar cap. Preserve every boundary
// vertex and improve the worse triangle of each pair at both output scales.
pub(super) fn improve(faces: &mut [[u32; 3]], point: impl Fn(u32) -> V, up: bool) {
    order(faces, point, up, false)
}

pub(super) fn order(faces: &mut [[u32; 3]], point: impl Fn(u32) -> V, up: bool, delaunay: bool) {
    let orient = |[a, b, c]: [u32; 3]| if up { [a, b, c] } else { [c, b, a] };
    let quality = |ids: [u32; 3]| ratio(orient(ids).map(&point));
    let mut edges = adjacency::Edges::new(faces.len());
    for _ in 0..if delaunay { 48 } else { 12 } {
        edges.reset(faces);
        let mut changed = false;
        for i in 0..faces.len() {
            // Keep the diagonal visit order without a slice rotation per edge.
            let [x, y, z] = faces[i];
            for tri in [[y, z, x], [z, x, y], [x, y, z]] {
                let [a, b, c] = tri;
                if let Some((j, d)) = edges.opposite(i, tri) {
                    // An earlier exchange may have retired this diagonal.
                    if ![a, b, d].iter().all(|v| faces[j].contains(v)) {
                        continue;
                    }
                    let x = [c, a, d];
                    let y = [d, b, c];
                    let swap = if delaunay {
                        let cot = |v| {
                            let u = sub(point(a), point(v));
                            let w = sub(point(b), point(v));
                            dot(u, w) / cross(u, w).abs()
                        };
                        cot(c) + cot(d) < -1e-8
                    } else {
                        quality(x).min(quality(y)) > quality(tri).min(quality(faces[j])) + 1e-10
                    };
                    if swap && stable(orient(x).map(&point)) && stable(orient(y).map(&point)) {
                        faces[j] = x;
                        faces[i] = y;
                        changed = true;
                        break;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
}
fn crosses(a: V, b: V, c: V, d: V) -> bool {
    let s = side(a, b, c);
    let t = side(a, b, d);
    let u = side(c, d, a);
    let v = side(c, d, b);
    s * t <= 0.
        && u * v <= 0.
        && (s.abs() + t.abs() > 1e-12
            || dot(sub(c, a), sub(c, b)) < 0.
            || dot(sub(d, a), sub(d, b)) < 0.)
}
// A drill can rotate the sampling frame after the cap was planned.
// Retest the final XY coordinates, changing only unstable diagonals.
pub(super) fn stabilize(faces: &mut [[u32; 3]], vertices: &[Point], up: bool) -> bool {
    let point = |i: u32| xy(vertices[i as usize]);
    let orient = |[a, b, c]: [u32; 3]| if up { [a, b, c] } else { [c, b, a] };
    for i in 0..faces.len() {
        let ids = orient(faces[i]);
        if !stable(ids.map(point)) {
            if let Some(f) = flip_ear(faces, ids, point, orient) {
                faces[i] = f;
            } else {
                return false;
            }
        }
    }
    true
}

// An ear can invert when rounded to one of the two export
// scales. Exchange a diagonal with an adjacent triangle of this cap only.
// Both replacements must lie inside the pair and survive both scales.
fn flip_ear(
    faces: &mut [[u32; 3]],
    mut ids: [u32; 3],
    point: impl Fn(u32) -> V,
    orient: impl Fn([u32; 3]) -> [u32; 3],
) -> Option<[u32; 3]> {
    for _ in 0..3 {
        ids.rotate_left(1);
        let [x, y, z] = ids;
        for face in faces.iter_mut().rev() {
            let mut other = orient(*face);
            let Some(i) = other.iter().position(|&v| v == y) else {
                continue;
            };
            other.rotate_left(i);
            if other[1] != x {
                continue;
            }
            let d = other[2];
            let pair = [[z, x, d], [d, y, z]];
            if pair.iter().all(|tri| {
                let [a, b, c] = tri.map(&point);
                side(a, b, c) > 1e-10 * norm(sub(c, a)).max(0.001) && stable([a, b, c])
            }) {
                *face = orient(pair[0]);
                return Some(orient(pair[1]));
            }
            break;
        }
    }
    None
}
// Openings in line can be bridged along their own edges, which leaves only
// flat ears. Retry a failed cap with bridges that turn away from both edges,
// then from the other sides. A cap that closes at once is never changed.
pub(super) fn triangulate(
    mesh: &mut Mesh,
    rings: Vec<Vec<u32>>,
    up: bool,
    axes: [usize; 2],
) -> Result<()> {
    let first = mesh.faces.len();
    if rings.len() < 3 {
        return clip(mesh, rings, up, axes, 0., (0, 1.));
    }
    let mut result = Ok(());
    let sides = [(0, 1.), (0, -1.), (1, 1.), (1, -1.)];
    let turned = [1e-3, 0.03].map(|turn| sides.map(|from| (turn, from)));
    for (turn, from) in [(0., sides[0])].iter().chain(turned.iter().flatten()) {
        let attempt = clip(mesh, rings.clone(), up, axes, *turn, *from);
        if attempt.is_ok() {
            return attempt;
        }
        mesh.faces.truncate(first);
        // The first message describes the authored cap.
        result = result.and(attempt);
    }
    result
}
fn clip(
    mesh: &mut Mesh,
    mut rings: Vec<Vec<u32>>,
    up: bool,
    axes: [usize; 2],
    turn: f64,
    from: (usize, f64),
) -> Result<()> {
    if rings.iter().map(Vec::len).sum::<usize>() > MAX_CAP_VERTICES {
        return Err("prism cap vertex limit exceeded".into());
    }
    let point = |i: u32| axes.map(|axis| mesh.vertices[i as usize][axis]);
    let mut walls = vec![];
    for ring in &rings {
        walls.extend(
            ring.iter()
                .copied()
                .zip(ring.iter().copied().cycle().skip(1)),
        );
    }
    let mut poly = rings.remove(0);
    let mut bridges = vec![];
    let rightmost = |v: &Vec<u32>| {
        v.iter()
            .map(|&i| point(i)[from.0] * from.1)
            .fold(f64::NEG_INFINITY, f64::max)
    };
    rings.sort_by(|a, b| rightmost(b).total_cmp(&rightmost(a)));
    for mut hole in rings {
        let max = rightmost(&hole);
        let k = hole
            .iter()
            .position(|&i| point(i)[from.0] * from.1 == max)
            .unwrap();
        hole.rotate_left(k);
        let a = hole[0];
        let p = point(a);
        let visible = |b: u32| {
            let q = point(b);
            if walls.iter().chain(&bridges).any(|&(c, d)| {
                ![c, d].contains(&a) && ![c, d].contains(&b) && crosses(p, q, point(c), point(d))
            }) {
                return false;
            }
            let [x, y] = [(p[0] + q[0]) * 0.5, (p[1] + q[1]) * 0.5];
            walls
                .iter()
                .filter(|&&(i, j)| {
                    let u = point(i);
                    let v = point(j);
                    (u[1] > y) != (v[1] > y)
                        && x < u[0] + (v[0] - u[0]) * (y - u[1]) / (v[1] - u[1])
                })
                .count()
                % 2
                == 1
        };
        let dist = |i: usize| norm(sub(p, point(poly[i])));
        let mut candidates: Vec<_> = (0..poly.len()).collect();
        candidates.sort_by(|&i, &j| dist(i).total_cmp(&dist(j)));
        // A bridge repeats its endpoint. Only the occurrence whose interior
        // wedge contains the new ray may accept another incident bridge.
        let accepts = |ring: &[u32], i: usize, target: V| {
            let n = ring.len();
            let [a, b, c] = [(i + n - 1) % n, i, (i + 1) % n].map(|j| point(ring[j]));
            let reach = turn * norm(sub(target, b));
            let left = side(a, b, target) > reach * norm(sub(b, a));
            let right = side(b, c, target) > reach * norm(sub(c, b));
            if side(a, b, c) >= 0. {
                left && right
            } else {
                left || right
            }
        };
        let i = candidates
            .into_iter()
            .find(|&i| {
                accepts(&poly, i, p) && accepts(&hole, 0, point(poly[i])) && visible(poly[i])
            })
            .ok_or("no visible bridge for prism opening")?;
        let b = poly[i];
        bridges.push((a, b));
        hole.extend([a, b]);
        poly.splice(i + 1..i + 1, hole);
    }
    // Project once per occurrence. Bridges repeat their endpoints.
    let mut poly: Vec<_> = poly.into_iter().map(|id| (id, point(id))).collect();
    let first = mesh.faces.len();
    let orient = |[a, b, c]: [u32; 3]| if up { [a, b, c] } else { [c, b, a] };
    let (mut cursor, mut misses) = (0, 0);
    while poly.len() > 2 {
        let n = poly.len();
        let i = cursor % n;
        let corners = [poly[(i + n - 1) % n], poly[i], poly[(i + 1) % n]];
        let ids = corners.map(|v| v.0);
        let [a, b, c] = corners.map(|v| v.1);
        let eps = 1e-10 * norm(sub(c, a)).max(0.001);
        // Prefer the shorter of neighboring diagonals. A long chord
        // can leave a thin crescent that collapses on export.
        let sq = |a: V, b: V| {
            let v = sub(a, b);
            dot(v, v)
        };
        if (misses >= n
            || sq(a, c) < sq(b, poly[(i + n - 2) % n].1).min(sq(b, poly[(i + 2) % n].1)))
            && side(a, b, c) > eps
            && !poly.iter().any(|&(id, p)| {
                if ids.contains(&id) {
                    return false;
                }
                side(a, b, p) >= -eps && side(b, c, p) >= -eps && side(c, a, p) >= -eps
            })
        {
            // When every remaining ear is unstable, the adjacent face
            // can supply a different diagonal even before the final ear.
            let face = if stable([a, b, c]) {
                Some(orient(ids))
            } else if misses >= 2 * n {
                flip_ear(&mut mesh.faces[first..], ids, point, orient)
            } else {
                None
            };
            if let Some(face) = face {
                mesh.faces.push(face);
                poly.remove(i);
                cursor = i;
                misses = 0;
                continue;
            }
        }
        cursor = i + 1;
        misses += 1;
        if misses >= 3 * n {
            return Err("non-simple or unresolved prism cap".into());
        }
    }
    Ok(())
}
