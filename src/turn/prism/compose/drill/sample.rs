//! Sample planar faces and bore walls with a single set of trim vertices.
use super::*;

// Bound the sampled deviation on the rim and on the trim itself.
// The trim can bend faster than either circular cross section.
fn deviation(b: &Bore, sectors: &[exit::Wall], other: Option<&Bore>, a: f64, z: f64) -> f64 {
    let mut peak: f64 = 0.;
    for sign in [1., -1.] {
        let ts = [0., 0.25, 0.5, 0.75, 1.].map(|t| sign * (a + (z - a) * t));
        let mut check = |[p, u, m, v, q]: [Point; 5]| {
            let d = sub3(q, p);
            for x in [u, m, v] {
                let v = sub3(x, p);
                peak = peak.max(magnitude(advance(v, d, -dot3(d, v) / dot3(d, d))));
            }
        };
        for k in 0..2 {
            if !sectors.is_empty() {
                let angle = ts[2].rem_euclid(TAU);
                let i = sectors.partition_point(|s| s.range[1] < angle);
                check(ts.map(|t| sectors[i.min(sectors.len() - 1)].point(k, t)));
            } else if b.ends[k].reach > EPS {
                check(ts.map(|t| b.rim(k, t)))
            }
            if let Some(root) =
                other.filter(|o| o.spans(advance(b.frame.origin, b.lateral(ts[2]), 1.)))
            {
                check(ts.map(|t| b.joint(root, k, t)))
            }
        }
    }
    peak
}

// All members of a crossing sample the same transverse coordinates.
// Compact sampling only fills intervals where the adjacent wall's knots
// would exceed the requested angular step.
fn grids(
    bores: &[Bore],
    mouth: Option<&Bore>,
    walls: &[exit::Wall],
    quality: Resolution,
    compact: bool,
) -> Result<Vec<Vec<f64>>> {
    let mut out = vec![vec![]; bores.len() + usize::from(mouth.is_some())];
    for (i, root) in bores.iter().enumerate().filter(|(_, b)| b.trunk.is_none()) {
        let members = || {
            bores
                .iter()
                .chain(mouth)
                .enumerate()
                .filter(|(j, b)| *j == i || b.trunk == Some(i))
        };
        let offset = |b: &Bore| dot3(root.frame.axes[0], sub3(b.frame.origin, root.frame.origin));
        let mut knots = vec![];
        for (_, b) in members() {
            // Include every face transition, including the opposite rim.
            for wall in &walls[b.sectors.clone()] {
                knots.push(offset(b) + b.r * wall.range[0].cos());
            }
            for sign in [-1., 1.] {
                knots.push(offset(b) + sign * b.r)
            }
        }
        arrange::sort(&mut knots);
        // Smallest radii place their samples first.
        let group = members().collect::<Vec<_>>();
        for &(_, b) in group.iter().rev() {
            let h = offset(b);
            // Leave tolerance for the diagonals across the sloping band.
            let sag = quality.adaptive.map(|s| match mouth {
                Some(wide) if wide.name == b.name => 0.55 * s,
                _ => s,
            });
            let n = quality.for_grid(b.r, if compact { 2 } else { 4 }) / 2;
            let mut extra = vec![];
            if !compact && b.sectors.is_empty() {
                knots.extend((1..n).map(|j| h + b.r * (PI * j as f64 / n as f64).cos()));
                arrange::sort(&mut knots);
            }
            let other = b.trunk.or(b.notch).map(|j| &bores[j]);
            for w in knots.windows(2) {
                if w[0] < h - b.r - EPS || w[1] > h + b.r * b.clip.cos() + EPS {
                    continue;
                }
                let angle = |x: f64| ((x - h) / b.r).clamp(-1., 1.).acos();
                let (a, z) = (angle(w[1]), angle(w[0]));
                let step = PI / n as f64;
                let mut low = a;
                while z - low > 1e-9 {
                    let count = ((z - low) / step - 1e-8).ceil().max(1.);
                    let mut high = low + (z - low) / count;
                    if let Some(sag) = sag {
                        for _ in 0..8 {
                            let err = deviation(b, &walls[b.sectors.clone()], other, low, high);
                            if err <= sag {
                                break;
                            }
                            high = low + (high - low) * 0.99 * (sag / err).sqrt();
                        }
                    }
                    if z - high <= 1e-9 {
                        break;
                    }
                    if extra.len() >= 2048 {
                        return Err("too many bore trim samples".into());
                    }
                    extra.push(h + b.r * high.cos());
                    low = high;
                }
            }
            knots.extend(extra);
            arrange::sort(&mut knots);
            if knots.len() > 2048 {
                return Err("too many shared bore samples".into());
            }
        }
        for (j, b) in group {
            out[j] = knots
                .iter()
                .rev()
                .filter_map(|x| {
                    let d = x - offset(b);
                    (d.abs() <= b.r + EPS && d <= b.r * b.clip.cos() + EPS).then(|| {
                        if (d.abs() - b.r).abs() < EPS {
                            if d < 0. {
                                PI
                            } else {
                                0.
                            }
                        } else {
                            (d / b.r).acos()
                        }
                    })
                })
                .collect()
        }
    }
    Ok(out)
}

#[derive(Default)]
struct Sample {
    mesh: Mesh,
    ids: BTreeMap<Node, u32>,
    openings: BTreeMap<FaceId, Vec<Vec<Point>>>,
}
impl Sample {
    fn vertex(&mut self, p: Point) -> u32 {
        *self.ids.entry(key(p)).or_insert_with(|| {
            self.mesh.vertices.push(p);
            self.mesh.vertices.len() as u32 - 1
        })
    }
    fn plane(&mut self, f: Frame, up: bool, rings: Vec<Vec<Point>>, refine: bool) -> Result<()> {
        let mut m = Mesh::default();
        let mut map = vec![];
        let mut ids = vec![];
        for wire in rings {
            let mut ring = vec![];
            for p in wire {
                ring.push(m.vertices.len() as u32);
                m.vertices.push(local(f, p));
                map.push(self.vertex(p))
            }
            if !up {
                ring.reverse()
            }
            ids.push(ring);
        }
        cap::triangulate(&mut m, ids, up, [0, 1])?;
        cap::finish_cap(&mut m, 0, up, refine);
        for &point in &m.vertices[map.len()..] {
            map.push(self.vertex(f.point(point)))
        }
        if self.mesh.faces.len() + m.faces.len() > 1_000_000 {
            return Err("too many bore triangles".into());
        }
        self.mesh
            .faces
            .extend(m.faces.into_iter().map(|t| t.map(|i| map[i as usize])));
        Ok(())
    }
    fn distance(&self, a: u32, b: u32) -> f64 {
        let v = sub3(
            self.mesh.vertices[a as usize],
            self.mesh.vertices[b as usize],
        );
        dot3(v, v)
    }
    // Stitch two generators. At the end of an opening one generator can
    // carry additional vertices, which also belong to the adjacent strip.
    fn strip(&mut self, mut a: &[u32], mut b: &[u32], reverse: bool) {
        while a.len() > 1 || b.len() > 1 {
            let mut tri = if a.len() > 1
                && (b.len() == 1 || self.distance(a[1], b[0]) <= self.distance(a[0], b[1]))
            {
                let t = [a[0], a[1], b[0]];
                a = &a[1..];
                t
            } else {
                let t = [a[0], b[1], b[0]];
                b = &b[1..];
                t
            };
            if reverse {
                tri.reverse()
            }
            self.mesh.faces.push(tri)
        }
    }

    // Insert complete axial levels, skipping short gaps near trim curves.
    // Split each generator independently so neighboring strips agree.
    fn support(&mut self, col: &mut Vec<u32>, b: &Bore, step: f64) {
        let mut out = vec![col[0]];
        for pair in col.windows(2) {
            let [p, q] = [pair[0], pair[1]].map(|i| self.mesh.vertices[i as usize]);
            let [a, z] = [p, q].map(|p| dot3(sub3(p, b.center(0)), b.axis()) / step);
            let mut k = (a + 0.35).ceil();
            while k < z - 0.35 {
                out.push(self.vertex(advance(p, b.axis(), (k - a) * step)));
                k += 1.;
            }
            out.push(pair[1]);
        }
        *col = out;
    }
    // Split long strips only between shared seams. Exposed straight
    // edges on the step belong to plane wires and must stay intact.
    fn balance(&mut self, col: &mut Vec<u32>, frame: Frame, width: f64, span: Option<[f64; 2]>) {
        let mut out = vec![col[0]];
        for pair in col.windows(2) {
            let [p, q] = [pair[0], pair[1]].map(|i| self.mesh.vertices[i as usize]);
            let [lo, hi] = [p, q].map(|p| local(frame, p)[2]);
            if span.is_none_or(|[a, z]| hi >= a - EPS && lo <= z + EPS) {
                let n = (((hi - lo) / (width * 14.)).ceil() as usize).clamp(1, 8);
                for i in 1..n {
                    out.push(self.vertex(advance(
                        p,
                        frame.axes[2],
                        (hi - lo) * i as f64 / n as f64,
                    )))
                }
            }
            out.push(pair[1]);
        }
        *col = out;
    }
    fn wall(
        &mut self,
        b: &Bore,
        other: &[&Bore],
        angles: &[f64],
        sectors: &[exit::Wall],
        sign: f64,
        rings: bool,
    ) -> Result<()> {
        // On a trimmed end wall the barrel supplies the two limits
        // of each generator. The remaining spans are holes as usual.
        let (barrel, other) = if b.role == WallRole::EndWall {
            (Some(other[0]), &other[1..])
        } else {
            (None, other)
        };
        let point = |t| advance(b.frame.origin, b.lateral(t), 1.);
        for (i, w) in angles.windows(2).enumerate() {
            let mid = point(sign * (w[0] + w[1]) * 0.5);
            if barrel.is_some_and(|o| !o.spans(mid)) {
                continue;
            }
            let angle = (sign * (w[0] + w[1]) * 0.5).rem_euclid(TAU);
            let sector = sectors.get(sectors.partition_point(|s| s.range[1] < angle));
            let mut sides = [w[0], w[1]].map(|theta| {
                let t = sign * theta;
                let p = point(t);
                if b.finish.is_some_and(|r| r.round) {
                    return vec![(0..2)
                        .map(|k| self.vertex(b.joint(other[0], k, t)))
                        .collect()];
                }
                if b.role.between() {
                    return vec![b
                        .heights(other[0], p)
                        .into_iter()
                        .enumerate()
                        .map(|(k, z)| self.vertex(advance(p, b.axis(), b.trim_depth(k, z))))
                        .collect()];
                }
                let mut spans = vec![];
                for o in other {
                    if o.spans(p) {
                        let [lo, hi] = b.heights(o, p);
                        spans.push((lo, hi, o.spans(mid)))
                    }
                }
                spans.sort_by(|x, y| x.0.total_cmp(&y.0));
                let mut cols = vec![];
                let at = angle + sign * (theta - (w[0] + w[1]) * 0.5);
                let mut rim = |k: usize| {
                    if let Some(o) = barrel {
                        return vec![self.vertex(advance(p, b.axis(), b.heights(o, p)[k]))];
                    }
                    if let Some(s) = sector {
                        if let Some(side) = s.range.iter().position(|u| (at - u).abs() <= 1e-9) {
                            return s
                                .chain(side, k, b.ends[0].z)
                                .iter()
                                .map(|&p| self.vertex(p))
                                .collect::<Vec<_>>();
                        }
                        vec![self.vertex(s.point(k, t))]
                    } else {
                        vec![self.vertex(b.rim(k, t))]
                    }
                };
                let mut col = rim(0);
                let last = rim(1);
                for (lo, hi, active) in spans {
                    col.push(self.vertex(advance(p, b.axis(), lo)));
                    if active {
                        cols.push(col);
                        col = vec![self.vertex(advance(p, b.axis(), hi))];
                    }
                }
                col.extend(last);
                // At the two poles a trimmed generator is just one point.
                if barrel.is_some() {
                    col.dedup();
                }
                cols.push(col);
                cols
            });
            if rings {
                let length = b.ends[1].z - b.ends[0].z;
                for (j, cols) in (i..=i + 1).zip(&mut sides) {
                    // An exposed generator is shared with a planar face.
                    // Its endpoints must stay identical on both sides.
                    if b.clip > 0. && j == 0 {
                        continue;
                    }
                    let gap = |k: usize| (angles[k] - angles[k - 1]) * b.r;
                    let width = gap(j.max(1)).min(gap((j + 1).min(angles.len() - 1)));
                    let levels = ((length / (width * 16.)).ceil() as usize)
                        .clamp(1, 4)
                        .next_power_of_two();
                    if sector.is_some() {
                        for col in cols {
                            self.balance(col, b.frame, width, Some(b.ends.map(|e| e.z)))
                        }
                    } else if levels > 1 {
                        for col in cols {
                            self.support(col, b, length / levels as f64);
                        }
                    }
                }
            }
            let [left, right] = &mut sides;
            if left.len() != right.len() {
                return Err("inconsistent bore intersection grid".into());
            }
            for (a, b) in left.iter().zip(right) {
                self.strip(a, b, sign < 0.)
            }
        }
        Ok(())
    }
}
pub(in super::super) fn mesh(
    c: &Composite,
    quality: Resolution,
    compact: bool,
    rings: bool,
) -> Result<Mesh> {
    if let Some(clip) = &c.clip {
        return clipped(clip, quality, rings);
    }
    let walls = c.exit.as_ref().map_or(&[][..], |x| x.walls.as_slice());
    let mut sample = Sample::default();
    // The inner and outer trim curves use different radii. Include both
    // in the shared transverse grid, but only widen the selected opening.
    let lip = c
        .bores
        .iter()
        .enumerate()
        .find_map(|(i, b)| b.mouth(&c.bores[0]).map(|(k, wide)| (i, k, wide)));
    let grids = grids(
        &c.bores,
        lip.as_ref().map(|x| &x.2),
        walls,
        quality,
        compact,
    )?;
    for (i, b) in c.bores.iter().enumerate() {
        let other = c
            .bores
            .iter()
            .enumerate()
            .filter_map(|(j, o)| (o.trunk == Some(i) || b.trunk == Some(j)).then_some(o))
            .collect::<Vec<_>>();
        let grid = &grids[i];
        let start = sample.mesh.faces.len();
        for sign in [1., -1.] {
            if let Some((j, k, wide)) = &lip {
                let drill = &c.bores[*j];
                if i == 0 && (sign * dot3(drill.axis(), b.frame.axes[1]) > 0.) == (*k == 1) {
                    let mut branch = other.clone();
                    let target = branch
                        .iter_mut()
                        .find(|x| std::ptr::eq(**x, drill))
                        .ok_or("missing rim drill")?;
                    *target = wide;
                    sample.wall(b, &branch, grid, &[], sign, rings)?;
                    continue;
                }
                if i == *j {
                    let angles = &grids[c.bores.len()];
                    let wall = &c.bores[0];
                    let rolls = b.finish.filter(|r| r.round).map(|rim| {
                        angles
                            .iter()
                            .map(|&t| b.roll(wall, rim, sign * t))
                            .collect::<Vec<_>>()
                    });
                    let rows = if let Some(arcs) = &rolls {
                        let span = arcs.iter().map(|arc| arc.span).fold(0., f64::max);
                        let step = quality.adaptive.map_or(TAU / quality.radial as f64, |s| {
                            (3. * s / (wide.minor - b.r)).sqrt()
                        });
                        ((span / step).ceil() as usize).max(3)
                    } else {
                        // Straight rulings only need to bound the diagonal.
                        let width = wide.r - b.r;
                        quality
                            .adaptive
                            .map_or(1, |s| (width / (4. * wide.r * s).sqrt()).ceil() as usize)
                    };
                    if rows.saturating_mul(angles.len()) > 250_000 {
                        return Err("too many rim samples".into());
                    }
                    let mut prev = grid
                        .iter()
                        .map(|&t| (sample.vertex(b.joint(wall, *k, sign * t)), t))
                        .collect::<Vec<_>>();
                    for row in 1..=rows {
                        let f = row as f64 / rows as f64;
                        let next = angles
                            .iter()
                            .enumerate()
                            .map(|(i, &t)| {
                                if let Some(arcs) = &rolls {
                                    return (sample.vertex(arcs[i].point(f)), t);
                                }
                                let q = wide.joint(wall, *k, sign * t);
                                let p = b.joint(wall, *k, sign * t);
                                let pt = if row == rows {
                                    q
                                } else {
                                    advance(p, sub3(q, p), f)
                                };
                                (sample.vertex(pt), t)
                            })
                            .collect::<Vec<_>>();
                        crate::turn::preview::zipper(
                            &mut sample.mesh,
                            &prev,
                            &next,
                            (*k == 1) != (sign < 0.),
                        );
                        prev = next;
                    }
                }
            }
            sample.wall(b, &other, grid, &walls[b.sectors.clone()], sign, rings)?;
            if sample.mesh.faces.len() > 1_000_000 {
                return Err("too many bore triangles".into());
            }
        }
        if c.exit.is_none() && matches!(b.role, WallRole::Stock | WallRole::Hole) {
            for k in 0..2 {
                let mut ring = grid
                    .iter()
                    .copied()
                    .chain(grid[1..grid.len() - 1].iter().rev().map(|t| -t))
                    .map(|a| b.rim(k, a))
                    .collect::<Vec<_>>();
                if k == 1 {
                    ring.reverse()
                }
                if let Some(id) = b.ends[k].face {
                    sample.openings.entry(id).or_default().push(ring)
                } else {
                    let cap_start = sample.mesh.faces.len();
                    let boundary = sample.mesh.vertices.len();
                    sample.plane(b.frame, k == 0, vec![ring], rings)?;
                    let up = (k == 0) == (b.axis()[2] > 0.);
                    if norm(xy(b.axis())) < 1e-12
                        && !cap::stabilize(
                            &mut sample.mesh.faces[cap_start..],
                            &sample.mesh.vertices,
                            up,
                        )
                    {
                        // If neighboring ears both invert in export coordinates,
                        // pair opposite rim samples across the disk instead.
                        sample.mesh.faces.truncate(cap_start);
                        for p in sample.mesh.vertices.drain(boundary..) {
                            sample.ids.remove(&key(p));
                        }
                        let mut prev = vec![];
                        for &t in grid {
                            let mut col =
                                vec![sample.vertex(b.rim(k, t)), sample.vertex(b.rim(k, -t))];
                            col.dedup();
                            if !prev.is_empty() {
                                sample.strip(&prev, &col, k == 0)
                            }
                            prev = col;
                        }
                        cap::finish_cap(&mut sample.mesh, cap_start, up, rings);
                    }
                }
            }
        }
        if b.role.outside() {
            for f in &mut sample.mesh.faces[start..] {
                f.swap(1, 2);
            }
        }
    }
    if let Some(exit) = &c.exit {
        return breakout(sample, exit, quality, rings, &c.bores, &grids);
    }
    for (i, (f, patch)) in c.patches.iter().enumerate() {
        for (j, face) in patch.faces.iter().enumerate() {
            let mut wires = face
                .rings
                .iter()
                .map(|r| r.iter().map(|e| f.point(e.a)).collect())
                .collect::<Vec<_>>();
            wires.extend(sample.openings.remove(&(i, j)).unwrap_or_default());
            sample.plane(*f, face.cap.unwrap(), wires, rings)?
        }
    }
    Ok(sample.mesh)
}
fn breakout(
    mut sample: Sample,
    c: &exit::Exit,
    quality: Resolution,
    rings: bool,
    bores: &[Bore],
    grids: &[Vec<f64>],
) -> Result<Mesh> {
    let mut fractions = vec![];
    for (b, grid) in bores.iter().zip(grids) {
        for w in &c.walls[b.sectors.clone()] {
            let [lo, hi] = w.range;
            let mut ts = vec![0.];
            for &angle in grid {
                let t = if lo >= PI { TAU - angle } else { angle };
                if t > lo + 1e-9 && t < hi - 1e-9 {
                    ts.push((t - lo) / (hi - lo))
                }
            }
            if lo >= PI {
                ts[1..].reverse()
            }
            ts.push(1.);
            fractions.push(ts);
        }
    }
    for w in &c.walls[fractions.len()..] {
        let n = w.divisions(quality)?;
        fractions.push((0..=n).map(|i| i as f64 / n as f64).collect());
        let mut prev = w.ends[0]
            .iter()
            .map(|&p| sample.vertex(p))
            .collect::<Vec<_>>();
        for j in 1..=n {
            let mut next = if j == n {
                w.ends[1]
                    .iter()
                    .map(|&p| sample.vertex(p))
                    .collect::<Vec<_>>()
            } else {
                [0, 1]
                    .map(|k| sample.vertex(w.at(k, j as f64 / n as f64)))
                    .to_vec()
            };
            if rings && j < n {
                let width = (w.range[1] - w.range[0]) * w.radius / n as f64;
                sample.balance(&mut next, w.frame, width, None);
            }
            if prev.is_empty() || next.is_empty() {
                return Err("collapsed drill seam".into());
            }
            sample.strip(&prev, &next, false);
            prev = next;
        }
        if sample.mesh.faces.len() > 1_000_000 {
            return Err("too many bore triangles".into());
        }
    }
    for (frame, loops) in &c.planes {
        let mut outlines = vec![];
        for wire in loops {
            let mut points = vec![];
            for e in wire {
                match *e {
                    exit::Segment::Line(a, _) => points.push(a),
                    exit::Segment::Rim(i, k) => {
                        let ts = &fractions[i];
                        for j in 0..ts.len() - 1 {
                            points.push(
                                c.walls[i].at(k, ts[if k == 0 { j } else { ts.len() - 1 - j }]),
                            )
                        }
                    }
                }
            }
            outlines.push(points)
        }
        sample.plane(*frame, true, outlines, rings)?;
    }
    Ok(sample.mesh)
}

// Both cylinders and the end caps sample the same X values.
fn clipped(c: &clip::Clip, quality: Resolution, rings: bool) -> Result<Mesh> {
    use clip::Face::*;
    let edges = c.edges();
    let mut sample = Sample::default();
    let mut grid = vec![c.knots[0]];

    // Opposite cap crossings can be almost exactly aligned. Group
    // their sample columns, retaining each arc's own exact endpoint.
    let mut knots = c.knots.clone();
    let tolerance = quality.adaptive.unwrap_or(0.01).min(0.001) * 0.1;
    knots.dedup_by(|a, b| {
        *a - *b < tolerance
            && ![c.d - c.r, c.d + c.r].iter().any(|v| v == a || v == b)
            && !edges
                .iter()
                .any(|e| e.ends[0][0] == *b && e.ends[1][0] == *a)
    });
    let station = |x: f64| knots[knots.partition_point(|&v| v <= x) - 1];
    let visible = |x: f64| {
        edges
            .iter()
            .filter(move |e| station(e.ends[0][0]) < x && x < station(e.ends[1][0]))
    };
    let at = |e: &clip::Edge, x: f64| {
        for p in e.ends {
            if station(p[0]) == x {
                return c.frame.point(p);
            }
        }
        e.at_x(c, x)
    };
    for interval in knots.windows(2) {
        let mid = (interval[0] + interval[1]) * 0.5;
        let (d, r) = if (mid - c.d).abs() < c.r {
            (c.d, c.r)
        } else {
            (0., c.radius)
        };
        let ang = |x: f64| ((x - d) / r).clamp(-1., 1.).acos();
        let sag = quality
            .adaptive
            .unwrap_or_else(|| r * (1. - (PI / quality.radial as f64).cos()));
        let mut left = interval[0];
        let mut pending = vec![interval[1]];
        while let Some(right) = pending.pop() {
            let x = d + r * ((ang(left) + ang(right)) * 0.5).cos();
            let refine = visible(mid).any(|e| {
                let p = at(e, left);
                let chord = sub3(at(e, right), p);
                let v = sub3(e.at_x(c, x), p);
                magnitude(cross3(chord, v)) > sag * magnitude(chord)
            });
            if refine {
                if pending.len() > 32 || x <= left || x >= right {
                    return Err("unstable sampling at the cap".into());
                }
                pending.extend([right, x])
            } else {
                if grid.len() >= 2048 {
                    return Err("too many shared bore samples".into());
                }
                grid.push(right);
                left = right;
            }
        }
    }
    // A cap uses the same columns as the cylinder and tool. In particular
    // avoid forming ears from three almost collinear samples near a pole.
    for face in [
        Cap(false),
        Cap(true),
        Side(false),
        Side(true),
        Drill(false),
        Drill(true),
    ] {
        let start = sample.mesh.faces.len();
        let (axis, reverse) = match face {
            Cap(upper) => (1, upper),
            Side(positive) => (2, !positive),
            Drill(upper) => (1, upper == c.common),
        };
        for w in grid.windows(2) {
            let x = 0.5 * (w[0] + w[1]);
            let mut hits = visible(x)
                .filter(|e| e.faces.contains(&face))
                .collect::<Vec<_>>();
            let value = |e: &clip::Edge| local(c.frame, e.at_x(c, x))[axis];
            hits.sort_by(|a, b| value(a).total_cmp(&value(b)));
            let (pairs, extra) = hits.as_chunks::<2>();
            if !extra.is_empty() {
                return Err("unpaired cap boundary".into());
            }
            for pair in pairs {
                let [a, b] = [w[0], w[1]].map(|x| {
                    let [p, q] = [pair[0], pair[1]].map(|e| at(e, x));
                    let mut col = vec![sample.vertex(p)];
                    // A full generator on the other side of either drill
                    // pole needs the same split as the two adjacent strips.
                    if ((x - c.d).abs() - c.r).abs() < EPS {
                        let mut pole = local(c.frame, p);
                        let level = match face {
                            Side(_) => Some(c.h + c.slope * pole[1]),
                            Cap(_) if c.slope != 0. => Some((pole[2] - c.h) / c.slope),
                            _ => None,
                        };
                        if let Some(v) = level {
                            if v > pole[axis] + EPS && v < local(c.frame, q)[axis] - EPS {
                                pole[axis] = v;
                                col.push(sample.vertex(c.frame.point(pole)))
                            }
                        }
                    }
                    col.push(sample.vertex(q));
                    col.dedup();
                    col
                });
                sample.strip(&a, &b, reverse);
            }
        }
        if let Cap(up) = face {
            cap::finish_cap(
                &mut sample.mesh,
                start,
                up == (c.frame.axes[2][2] > 0.),
                rings,
            );
        }
    }
    Ok(sample.mesh)
}
