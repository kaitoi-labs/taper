//! A through drill can enter and leave on different faces around its rim.
//! Split once at each stock-edge crossing. Both writers consume these arcs.
use super::*;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Exit {
    pub planes: Vec<(Frame, Vec<Vec<Segment>>)>,
    pub walls: Vec<Wall>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Segment {
    Line(Point, Point),
    Rim(usize, usize),
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Wall {
    pub frame: Frame,
    pub radius: f64,
    pub normal: [Point; 2],
    pub center: [Point; 2],
    pub range: [f64; 2],
    pub ends: [Vec<Point>; 2],
}
impl Wall {
    pub fn at(&self, k: usize, f: f64) -> Point {
        self.point(k, self.range[0] + (self.range[1] - self.range[0]) * f)
    }
    // Cut the seam at an interior station. Both writers must include
    // every exposed step between the arc and the common axial strip.
    pub fn chain(&self, side: usize, k: usize, station: f64) -> &[Point] {
        let points = &self.ends[side];
        let i = points.partition_point(|&p| local(self.frame, p)[2] < station);
        if k == 0 {
            &points[..i]
        } else {
            &points[i..]
        }
    }
    pub(super) fn point(&self, k: usize, t: f64) -> Point {
        let (s, c) = t.sin_cos();
        let d = self.frame.vector([c * self.radius, s * self.radius, 0.]);
        let n = self.normal[k];
        let axis = self.frame.axes[2];
        advance(
            advance(self.center[k], d, 1.),
            axis,
            -dot3(d, n) / dot3(axis, n),
        )
    }
    // Positive angles bound a hole at entry, negative ones at exit.
    pub fn edge(&self, k: usize, t: f64) -> Point {
        self.at(k, if k == 0 { t } else { 1. - t })
    }
    pub fn divisions(&self, q: Resolution) -> Result<usize> {
        let mut n = ((self.range[1] - self.range[0]) / TAU * q.for_radius(self.radius) as f64)
            .ceil()
            .max(1.) as usize;
        if let Some(sag) = q.adaptive {
            // The space curve is an ellipse. Check its chord in 3D.
            while (0..2).any(|k| {
                (0..n).any(|i| {
                    let p = |x: f64| self.at(k, (i as f64 + x) / n as f64);
                    let a = p(0.);
                    let d = sub3(p(1.), a);
                    let v = sub3(p(0.5), a);
                    magnitude(advance(v, d, -dot3(v, d) / dot3(d, d))) > sag
                })
            }) {
                if n >= 512 {
                    return Err("ellipse exceeds the sampling budget".into());
                }
                n += 1;
            }
        }
        Ok(n)
    }
}
struct PlaneCut<'a> {
    frame: Frame,
    face: &'a Face,
    edges: Vec<Segment>,
}
impl PlaneCut<'_> {
    fn inside(&self, p: Point) -> bool {
        self.face
            .rings
            .iter()
            .filter(|r| cap::contains(r, xy(local(self.frame, p))))
            .count()
            % 2
            == 1
    }
    fn normal(&self) -> Point {
        self.frame.axes[2].map(|v| if self.face.cap == Some(true) { v } else { -v })
    }
    // Project an edge fragment inside the drill onto its normal section.
    // The signed triangle from the section origin has affine mean height.
    fn split(&mut self, l: &Leaf, angles: &mut Vec<f64>) -> Result<f64> {
        let mut flux = 0.;
        let mut parallel = Vec::new();
        let n = self.normal();
        let axis = l.frame.axes[2];
        let slope = dot3(axis, n);
        let flat = slope.abs() < 1e-10;
        for e in std::mem::take(&mut self.edges) {
            let Segment::Line(a, b) = e else {
                self.edges.push(e);
                continue;
            };
            let [u, v] = [a, b].map(|p| local(l.frame, p));
            let d = sub3(v, u);
            let mut cuts = vec![0., 1.];
            let dd = dot(xy(d), xy(d));
            if dd > 1e-20 {
                let t = -dot(xy(u), xy(d)) / dd;
                let nearest = norm(xy(advance(u, d, t)));
                if (nearest - l.radius).abs() <= EPS && (0.0..=1.0).contains(&t) {
                    return Err(format!("{}: tangent stock edge", l.name));
                }
                if nearest < l.radius {
                    let delta = ((l.radius * l.radius - nearest * nearest) / dd).sqrt();
                    for s in [t - delta, t + delta] {
                        if s < -1e-10 || s > 1. + 1e-10 {
                            continue;
                        }
                        let [x, y, z] = advance(u, d, s);
                        if s <= 1e-10 || s >= 1. - 1e-10 || z <= l.z[0] + EPS || z >= l.z[1] - EPS {
                            return Err(format!(
                                "{}: drill through the stock, clear of vertices",
                                l.name
                            ));
                        }
                        cuts.push(s);
                        angles.push(y.atan2(x).rem_euclid(TAU));
                        if flat {
                            parallel.push(advance(a, sub3(b, a), s))
                        }
                    }
                }
            }
            cuts.sort_by(f64::total_cmp);
            for w in cuts.windows(2) {
                let [p, q] = [w[0], w[1]].map(|t| advance(u, d, t));
                if norm(xy(advance(u, d, (w[0] + w[1]) * 0.5))) > l.radius {
                    self.edges
                        .push(Segment::Line(l.frame.point(p), l.frame.point(q)));
                } else if !flat {
                    let z0 = dot3(sub3(a, l.frame.origin), n) / slope;
                    flux += cross(xy(p), xy(q)) * (p[2] + q[2] + z0) / 6.;
                }
            }
        }
        // A face parallel to the tool cuts straight generators, not ellipses.
        let side = cross3(n, axis);
        parallel.sort_by(|&a, &b| dot3(a, side).total_cmp(&dot3(b, side)));
        while let Some(&p) = parallel.first() {
            let count = parallel.partition_point(|&q| dot3(sub3(q, p), side) < EPS);
            let mut line = parallel.drain(..count).collect::<Vec<_>>();
            line.sort_by(|&a, &b| dot3(a, axis).total_cmp(&dot3(b, axis)));
            if line.len() % 2 != 0 {
                return Err("incomplete cut on parallel face".into());
            }
            for &[a, b] in line.as_chunks::<2>().0 {
                self.edges
                    .push(if dot3(sub3(a, l.frame.origin), side) > 0. {
                        Segment::Line(a, b)
                    } else {
                        Segment::Line(b, a)
                    })
            }
        }
        Ok(flux)
    }
}
impl Exit {
    fn drill(
        &mut self,
        l: &Leaf,
        planes: &mut [PlaneCut],
        limit: [f64; 2],
        clip: f64,
        primary: &mut Vec<usize>,
    ) -> Result<f64> {
        let mut angles = vec![0., PI * 0.5, PI, PI * 1.5, TAU];
        let mut volume = 0.;
        for face in &mut *planes {
            volume += face.split(l, &mut angles)?
        }
        arrange::sort(&mut angles);
        let start = self.walls.len();
        let axis = l.frame.axes[2];
        for w in angles.windows(2) {
            let (s, c) = ((w[0] + w[1]) * 0.5).sin_cos();
            let p = l.frame.point([l.radius * c, l.radius * s, 0.]);
            let mut hits = vec![];
            for (i, f) in planes.iter().enumerate() {
                let n = f.normal();
                let slope = dot3(n, axis);
                if slope.abs() < 1e-10 {
                    continue;
                }
                let a = f.frame.point(f.face.rings[0][0].a);
                let z = dot3(n, sub3(a, p)) / slope;
                if f.inside(advance(p, axis, z)) {
                    hits.push((z, i, dot3(n, sub3(a, l.frame.origin)) / slope))
                }
            }
            hits.sort_by(|a, b| a.0.total_cmp(&b.0));
            if hits.len() % 2 != 0 {
                return Err("unpaired drill sections".into());
            }
            let mut found = false;
            for pair in hits.as_chunks::<2>().0 {
                let shared = limit[0].is_finite() && pair[0].0 < limit[0] && pair[1].0 > limit[1];
                if shared {
                    primary.push(self.walls.len());
                    found = true;
                }
                let wall = Wall {
                    frame: l.frame,
                    radius: l.radius,
                    normal: pair.map(|(_, i, _)| planes[i].normal()),
                    center: pair.map(|(_, _, z)| advance(l.frame.origin, axis, z)),
                    range: [w[0], w[1]],
                    ends: Default::default(),
                };
                for (k, &(_, i, z0)) in pair.iter().enumerate() {
                    let slope = dot3(wall.normal[k], axis);
                    if (slope > 0.) != (k == 1) {
                        return Err("inverted opening".into());
                    }
                    let [x, y, _] = l
                        .frame
                        .axes
                        .map(|a| -l.radius * dot3(a, wall.normal[k]) / slope);
                    let height = |t: f64| z0 + x * t.cos() + y * t.sin();
                    let peak = y.atan2(x).rem_euclid(TAU);
                    for t in [w[0], w[1], peak, (peak + PI) % TAU] {
                        if !(w[0]..=w[1]).contains(&t) {
                            continue;
                        }
                        let z = height(t);
                        if shared
                            && ((k == 0 && z >= limit[0] - EPS) || (k == 1 && z <= limit[1] + EPS))
                        {
                            return Err(format!(
                                "{}: crossing must clear the whole opening",
                                l.name
                            ));
                        }
                        if z <= l.z[0] + EPS || z >= l.z[1] - EPS {
                            return Err(format!(
                                "{}: extend both ends past the entire opening",
                                l.name
                            ));
                        }
                    }
                    let primitive = |t: f64| z0 * t * 0.5 + (x * t.sin() - y * t.cos()) / 3.;
                    volume +=
                        slope.signum() * l.radius * l.radius * (primitive(w[1]) - primitive(w[0]));
                    planes[i].edges.push(Segment::Rim(self.walls.len(), k));
                }
                self.walls.push(wall);
                if self.walls.len() > 4096 {
                    return Err("too many drill intervals".into());
                }
            }
            if limit[0].is_finite() && !found && w[0] >= clip - 1e-9 && w[1] <= TAU - clip + 1e-9 {
                return Err(format!(
                    "{}: crossing needs material around the entire bore",
                    l.name
                ));
            }
        }
        if volume <= EPS || self.walls.len() == start {
            return Err(format!("{}: no through section", l.name));
        }
        // At a step, endpoints from both neighboring sectors split the
        // longer generator. Each incident surface must use those same edges.
        let mut levels = BTreeMap::<_, Vec<_>>::new();
        let station = |t: f64| (t.rem_euclid(TAU) * 1e10).round() as i64;
        for b in &self.walls[start..] {
            for (k, &t) in b.range.iter().enumerate() {
                levels
                    .entry(station(t))
                    .or_default()
                    .extend([0, 1].map(|i| local(l.frame, b.at(i, k as f64))[2]));
            }
        }
        for b in &mut self.walls[start..] {
            for (k, &t) in b.range.iter().enumerate() {
                let z = levels.get_mut(&station(t)).unwrap();
                arrange::sort(z);
                let p = b.at(0, k as f64);
                let lo = local(l.frame, p)[2];
                let hi = local(l.frame, b.at(1, k as f64))[2];
                b.ends[k] = z
                    .iter()
                    .filter(|&&h| h >= lo - EPS && h <= hi + EPS)
                    .map(|&h| advance(p, axis, h - lo))
                    .collect();
            }
        }
        Ok(volume)
    }

    fn point(&self, e: Segment, end: usize) -> Point {
        match e {
            Segment::Line(a, b) => [a, b][end],
            Segment::Rim(i, k) => self.walls[i].edge(k, end as f64),
        }
    }
    // Use identical incidence and connectivity rules for planar stock and
    // its trimmed result. A wide tool may sever an otherwise valid body.
    fn check(&self, volume: f64, bores: &[Bore]) -> Result<()> {
        let pair = |e| {
            let mid = match e {
                Segment::Line(..) => [0; 3],
                Segment::Rim(i, k) => key(self.walls[i].edge(k, 0.5)),
            };
            (key(self.point(e, 0)), key(self.point(e, 1)), mid)
        };
        let planes = self.planes.iter().map(|(_, rings)| {
            rings
                .iter()
                .map(|r| r.iter().copied().map(pair).collect::<Vec<_>>())
                .collect::<Vec<_>>()
        });
        // Validate the exterior independently of the curved saddle. Fill
        // its four trimmed generators with a temporary planar loop.
        let mut cap = Vec::new();
        let mut ends = BTreeMap::new();
        for (i, b) in bores.iter().enumerate().filter(|(_, b)| b.clip > 0.) {
            for (side, id) in [b.sectors.start, b.sectors.end - 1].into_iter().enumerate() {
                let mut chain = self.walls[id].ends[side].clone();
                let [p, q] = b.lip(&bores[1 - i], side);
                let k = chain.partition_point(|&v| local(b.frame, v)[2] < b.ends[0].z);
                chain.splice(k..k, [p, q]);
                ends.insert((id, side), chain);
                cap.push(pair(if side == 0 {
                    Segment::Line(q, p)
                } else {
                    Segment::Line(p, q)
                }));
            }
        }
        for k in 1..cap.len() {
            let j = (k..cap.len())
                .find(|&j| cap[j].0 == cap[k - 1].1)
                .ok_or("unpaired crossing rims")?;
            cap.swap(k, j)
        }
        let walls = self.walls.iter().enumerate().map(|(i, w)| {
            let mut ring = Vec::new();
            for k in 0..2 {
                let (a, b, m) = pair(Segment::Rim(i, k));
                ring.push((b, a, m));
                let chain = ends
                    .get(&(i, k))
                    .unwrap_or(&w.ends[k])
                    .windows(2)
                    .map(|p| pair(Segment::Line(p[k], p[1 - k])));
                if k == 0 {
                    ring.extend(chain)
                } else {
                    ring.extend(chain.rev())
                }
            }
            vec![ring]
        });
        check_wires(
            volume,
            planes
                .chain(walls)
                .chain((!cap.is_empty()).then_some(vec![cap])),
        )
    }
    fn close(&mut self, f: PlaneCut) -> Result<()> {
        let mut next = BTreeMap::new();
        let n = f.normal();
        for e in f.edges {
            if next.insert(key(self.point(e, 0)), e).is_some() {
                return Err("ambiguous drill corner".into());
            }
        }
        let mut wires = Vec::new();
        let mut holes = Vec::new();
        while let Some((&start, _)) = next.first_key_value() {
            let mut id = start;
            let mut wire = Vec::new();
            let mut area = 0.;
            loop {
                let e = next.remove(&id).ok_or("open rim on adjacent faces")?;
                let [a, b] = [0, 1].map(|k| self.point(e, k));
                area += dot3(cross3(a, b), n);
                if let Segment::Rim(i, _) = e {
                    let w = &self.walls[i];
                    let dt = w.range[1] - w.range[0];
                    area -= w.radius * w.radius * (dt - dt.sin()) / dot3(n, w.frame.axes[2]).abs()
                }
                wire.push(e);
                id = key(b);
                if id == start {
                    break;
                }
            }

            if area > 0. {
                wires.push(vec![wire]);
            } else {
                holes.push(wire);
            }
        }
        // A drill can separate a narrow land into several islands. Rim
        // chords differ from the boundary only inside the removed tool,
        // so a witness on a disjoint hole has the same containment.
        let project = |e| xy(local(f.frame, self.point(e, 0)));
        for hole in holes {
            let p = project(hole[0]);
            let owner = wires
                .iter_mut()
                .find(|island| {
                    let ring = island[0].iter().copied().map(project).collect::<Vec<_>>();
                    arrange::contains(&ring, p)
                })
                .ok_or("uncontained hole on drilled stock")?;
            owner.push(hole);
        }
        for wires in wires {
            let mut plane = f.frame;
            plane.origin = self.point(wires[0][0], 0);
            plane.axes[2] = n;
            plane.axes[1] = cross3(n, plane.axes[0]);
            self.planes.push((plane, wires));
        }
        Ok(())
    }
}
// The result of any ordered program is contained in the union of the
// input prisms. Overlap between tools outside all their boxes is harmless.
// Include subtractive operands too, to stay conservative under nesting.
fn bounds(a: &Leaf) -> [(f64, f64); 3] {
    std::array::from_fn(|j| {
        let [x, y] = a.z.map(|z| a.frame.origin[j] + z * a.frame.axes[2][j]);
        let (mut lo, mut hi) = (-a.radius, a.radius);
        for &[u, v] in &a.poly {
            let d = a.frame.vector([u, v, 0.])[j];
            lo = lo.min(d);
            hi = hi.max(d);
        }
        (x.min(y) + lo, x.max(y) + hi)
    })
}
// A supporting plane parallel to both axes truncates the same transverse
// coordinate on both cylinders. Point the common perpendicular outwards.
// The sector pass below still requires full stock on the retained interval.
fn trim(model: &Composite, bores: &mut [Bore], full: f64) -> f64 {
    let [a, b] = bores else { return full };
    if b.trunk != Some(0) || b.notch.is_some() {
        return full;
    }
    for sign in [1., -1.] {
        let n = a.frame.axes[0].map(|v| v * sign);
        let height = |p| dot3(n, sub3(p, a.frame.origin));
        let mut top = f64::NEG_INFINITY;
        for (f, patch) in &model.patches {
            for edge in patch
                .faces
                .iter()
                .flat_map(|face| face.rings.iter().flatten())
            {
                top = top.max(height(f.point(edge.a)));
            }
        }
        let d = height(b.frame.origin);
        if (top - d).abs() >= b.r - EPS {
            continue;
        }
        a.align(n);
        b.align(n);
        a.clip = (top / a.r).acos();
        b.clip = ((top - d) / b.r).acos();
        return overlap(a.r, b.r, d, magnitude(cross3(a.axis(), b.axis())), top);
    }
    full
}

pub(super) fn resolve(
    mut model: Composite,
    stock: &[Leaf],
    leaves: &[Leaf],
    reason: String,
) -> Result<Composite> {
    let boxes = stock.iter().map(bounds).collect::<Vec<_>>();

    // Only put interacting tools on a common grid. Independent cutters
    // can still pass through empty space or several separate ribs.
    let mut pairs = std::collections::BTreeSet::new();
    let mut active = vec![false; leaves.len()];
    for (i, l) in leaves.iter().enumerate() {
        for (j, m) in leaves[..i].iter().enumerate() {
            let d = sub3(l.frame.origin, m.frame.origin);
            let c = cross3(l.frame.axes[2], m.frame.axes[2]);
            let gap = if magnitude(c) < 1e-10 {
                magnitude(cross3(d, m.frame.axes[2]))
            } else {
                dot3(d, normalized(c)).abs()
            };
            if gap > l.radius + m.radius + EPS {
                continue;
            }
            let (a, b) = (bounds(l), bounds(m));
            if boxes.iter().any(|slab| {
                (0..3).all(|j| {
                    a[j].0.max(b[j].0).max(slab[j].0) <= a[j].1.min(b[j].1).min(slab[j].1) + EPS
                })
            }) {
                pairs.insert((i, j));
                active[i] = true;
                active[j] = true;
            }
        }
    }
    let mut ids = (0..leaves.len()).filter(|&i| active[i]).collect::<Vec<_>>();
    ids.sort_by(|&i, &j| leaves[j].radius.total_cmp(&leaves[i].radius));
    let mut bores = ids
        .iter()
        .map(|&i| Bore::cylinder(&leaves[i], WallRole::Hole))
        .collect::<Vec<_>>();
    let (overlap, limits) = connect(&mut bores, |i, j| {
        pairs.contains(&(ids[i].max(ids[j]), ids[i].min(ids[j])))
    })?;
    model.volume += trim(&model, &mut bores, overlap);
    let mut planes = Vec::new();
    for &(frame, ref patch) in &model.patches {
        for face in &patch.faces {
            if face.cap.is_none() {
                return Err(reason);
            }
            let edges = face
                .rings
                .iter()
                .flatten()
                .map(|e| Segment::Line(frame.point(e.a), frame.point(e.b)))
                .collect();
            planes.push(PlaneCut { frame, face, edges });
        }
    }
    let mut cuts = Exit {
        planes: vec![],
        walls: vec![],
    };
    let mut primary = vec![];
    for ((b, &i), limit) in bores.iter_mut().zip(&ids).zip(limits) {
        let l = &leaves[i];
        let tool = Leaf {
            frame: b.frame,
            z: l.z,
            radius: b.r,
            name: l.name.clone(),
            poly: vec![],
        };
        let start = primary.len();
        model.volume -= cuts.drill(&tool, &mut planes, limit, b.clip, &mut primary)?;
        model.radius = model.radius.max(b.r);
        if !limit[0].is_finite() {
            return Err(format!("{}: no interior crossing", l.name));
        }
        if b.clip > 0. {
            let mut next = b.clip;
            for &id in &primary[start..] {
                let [a, z] = cuts.walls[id].range;
                if (a - next).abs() > 1e-9 {
                    return Err("discontinuous open crossing".into());
                }
                next = z;
            }
            if (next + b.clip - TAU).abs() > 1e-9 {
                return Err("incomplete open crossing".into());
            }
        }
        b.sectors = start..primary.len();
        for (end, h) in b.ends.iter_mut().zip(limit) {
            end.z = h;
        }
    }
    // A tilted drill can leave a second, disjoint strip outside the
    // crossing. Keep only the continuous band on the shared sampling grid.
    if primary.len() != cuts.walls.len() {
        let mut rank = vec![usize::MAX; cuts.walls.len()];
        for (j, i) in primary.into_iter().enumerate() {
            rank[i] = j;
        }
        let mut walls = cuts.walls.into_iter().enumerate().collect::<Vec<_>>();
        walls.sort_by_key(|(i, _)| rank[*i]);
        cuts.walls = walls
            .into_iter()
            .enumerate()
            .map(|(j, (i, w))| {
                rank[i] = j;
                w
            })
            .collect();
        for plane in &mut planes {
            for e in &mut plane.edges {
                if let Segment::Rim(i, _) = e {
                    *i = rank[*i]
                }
            }
        }
    }
    model.bores = bores;
    for (l, used) in leaves.iter().zip(active) {
        if used {
            continue;
        }
        model.volume -= cuts.drill(
            l,
            &mut planes,
            [f64::INFINITY, f64::NEG_INFINITY],
            0.,
            &mut vec![],
        )?;
        model.radius = model.radius.max(l.radius);
    }
    for f in planes {
        cuts.close(f)?
    }
    cuts.check(model.volume, &model.bores)?;
    model.exit = Some(cuts);
    Ok(model)
}
