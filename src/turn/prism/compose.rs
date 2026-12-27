//! Ordered solid operations. Intersect supporting planes, keep the intervals
//! that separate material from air, then close the wires in each plane.
//! Full circular sections share those wires with cylindrical wall strips.
pub(crate) mod drill;
use super::*;
use crate::{
    design::{Boolean, Operand, Profile, MAX_NODES},
    frame::{Frame, IDENTITY},
    mesh::{cross as cross3, dot as dot3, sub as sub3, Mesh, Resolution},
};
use circles::Circle;
const PROBE: f64 = 1e-5;
type Steps = [(Boolean, Operand)];

fn advance(a: Point, d: Point, t: f64) -> Point {
    std::array::from_fn(|i| a[i] + d[i] * t)
}
fn magnitude(d: Point) -> f64 {
    dot3(d, d).sqrt()
}
fn normalized(d: Point) -> Point {
    let l = magnitude(d);
    d.map(|x| x / l)
}
fn local(f: Frame, p: Point) -> Point {
    f.axes.map(|a| dot3(a, sub3(p, f.origin)))
}
fn basis(mut n: Point) -> Frame {
    if n.iter().find(|v| v.abs() > 1e-9).is_some_and(|v| *v < 0.) {
        n = n.map(|v| -v)
    }
    let a = if n[1].abs() < 0.9 {
        [0., 1., 0.]
    } else {
        [0., 0., 1.]
    };
    let u = normalized(cross3(a, n));
    Frame {
        axes: [u, cross3(n, u), n],
        ..IDENTITY
    }
}
struct Plane {
    f: Frame,
    d: f64,
    // Only polygonal supports can contribute a straight boundary segment.
    lo: Point,
    hi: Point,
}
impl Plane {
    fn covers(&self, p: Point) -> bool {
        (0..3).all(|i| p[i] >= self.lo[i] - EPS && p[i] <= self.hi[i] + EPS)
    }
    fn normal(&self) -> Point {
        self.f.axes[2]
    }
    fn at(&self, p: Point) -> f64 {
        dot3(self.normal(), p) - self.d
    }
}
pub(super) struct Leaf {
    frame: Frame,
    z: [f64; 2],
    pub(super) poly: Vec<V>,
    pub(super) radius: f64,
    pub(super) name: String,
}
impl Leaf {
    fn inside(&self, p: Point) -> bool {
        let [x, y, z] = local(self.frame, p);
        z > self.z[0]
            && z < self.z[1]
            && if self.radius > 0. {
                x * x + y * y < self.radius * self.radius
            } else {
                arrange::contains(&self.poly, [x, y])
            }
    }
    pub(super) fn point(&self, p: V, i: usize) -> Point {
        self.frame.point(lift(p, self.z[i]))
    }
}
#[derive(Default)]
struct Program {
    leaves: Vec<Leaf>,
    code: Vec<Option<Boolean>>,
    planes: Vec<Plane>,
}
impl Program {
    fn add(&mut self, normal: Point, p: Point, corners: impl Iterator<Item = Point>) {
        let f = basis(normal);
        let id = self
            .planes
            .iter()
            .position(|s| magnitude(sub3(s.normal(), f.axes[2])) < 1e-10 && s.at(p).abs() < EPS)
            .unwrap_or_else(|| {
                self.planes.push(Plane {
                    f,
                    d: dot3(f.axes[2], p),
                    lo: [f64::INFINITY; 3],
                    hi: [f64::NEG_INFINITY; 3],
                });
                self.planes.len() - 1
            });
        let plane = &mut self.planes[id];
        for q in corners {
            for (i, c) in q.into_iter().enumerate() {
                plane.lo[i] = plane.lo[i].min(c);
                plane.hi[i] = plane.hi[i].max(c);
            }
        }
    }
    fn compile(&mut self, steps: &Steps, parent: Frame, budget: &mut usize) -> Result<()> {
        if steps.is_empty() {
            return Err("empty composition".into());
        }
        for (i, (op, s)) in steps.iter().enumerate() {
            if *budget == 0
                || (*op == Boolean::Start) != (i == 0)
                || !crate::design::valid_name(&s.name)
            {
                return Err("invalid or excessive solid expression".into());
            }
            *budget -= 1;
            let frame =
                Frame::local(s.degrees, s.millidegrees, s.at.map(Length::mm), false)?.then(&parent);
            if let Profile::Compose(children) = &s.profile {
                self.compile(children, frame, budget)?;
            } else {
                let (poly, z, radius) = match &s.profile {
                    Profile::Cylinder { diameter, height } => (
                        vec![],
                        [0., height.positive("height")?.mm()],
                        diameter.positive("diameter")?.mm() / 2.,
                    ),
                    Profile::Plate {
                        size,
                        bore: None,
                        socket: None,
                        bevel,
                    } => {
                        let (poly, z) = arrange::footprint(&Blank::Box {
                            size: *size,
                            hollow: None,
                            bevel: *bevel,
                        })?;
                        (poly, z, 0.)
                    }
                    Profile::Extrude {
                        stock: stock @ Blank::Polygon { .. },
                        prisms,
                    } if prisms.is_empty() => {
                        let (poly, z) = arrange::footprint(stock)?;
                        (poly, z, 0.)
                    }
                    _ => return Err(format!("{}: unsupported solid operand", s.name)),
                };
                let l = Leaf {
                    frame,
                    z,
                    poly,
                    radius,
                    name: s.name.clone(),
                };
                for k in 0..2 {
                    self.add(
                        frame.axes[2],
                        l.point([0.; 2], k),
                        l.poly.iter().map(|&v| l.point(v, k)),
                    );
                }
                for (a, b) in edges(&l.poly) {
                    let [x, y] = unit(sub(b, a));
                    self.add(
                        frame.vector([y, -x, 0.]),
                        l.point(a, 0),
                        [a, b]
                            .into_iter()
                            .flat_map(|v| [l.point(v, 0), l.point(v, 1)]),
                    );
                }
                if self.planes.len() > 80 {
                    return Err("solid composition exceeds 80 distinct planes".into());
                }
                self.leaves.push(l);
                self.code.push(None);
            }
            if i != 0 {
                self.code.push(Some(*op))
            }
        }
        Ok(())
    }
    fn solid(&self, p: Point) -> bool {
        let mut stack = [false; MAX_NODES];
        let mut next = 0;
        let mut leaves = self.leaves.iter();
        for op in &self.code {
            if let Some(op) = op {
                next -= 1;
                let b = stack[next];
                let a = &mut stack[next - 1];
                match op {
                    Boolean::Union => *a |= b,
                    Boolean::Subtract => *a &= !b,
                    Boolean::Intersect => *a &= b,
                    Boolean::Start => unreachable!(),
                }
            } else {
                stack[next] = leaves.next().unwrap().inside(p);
                next += 1
            }
        }
        stack[0]
    }
    // +1 is the positive cap, -1 the negative cap. Zero is interior or air.
    fn facing(&self, p: Point, n: Point, h: f64) -> i8 {
        self.solid(advance(p, n, -h)) as i8 - self.solid(advance(p, n, h)) as i8
    }
    fn lines(&self, face: &Plane) -> Result<[Ring; 2]> {
        let mut result = [vec![], vec![]];
        let n = face.normal();
        let mut seen = BTreeSet::new();
        for plane in &self.planes {
            if (0..3).any(|i| face.lo[i] > plane.hi[i] + EPS || plane.lo[i] > face.hi[i] + EPS) {
                continue;
            }
            let d = cross3(n, plane.normal());
            let len = magnitude(d);
            if len < 1e-10 {
                continue;
            }
            let d = normalized(d);
            let across = cross3(n, d);
            let o = n.map(|v| v * face.d);
            let origin = advance(o, across, plane.at(o) / len);
            let mut knots = vec![];
            for other in &self.planes {
                let slope = dot3(other.normal(), d);
                if slope.abs() > 1e-10 {
                    knots.push(-other.at(origin) / slope)
                }
            }
            arrange::sort(&mut knots);
            for w in knots.windows(2) {
                let mid = advance(origin, d, w[0] + 0.437 * (w[1] - w[0]));
                if !face.covers(mid) || !plane.covers(mid) {
                    continue;
                }
                let delta = PROBE.min((w[1] - w[0]) * 0.1);
                let side = |t| self.facing(advance(mid, across, t), n, delta * len * 0.01);
                let (left, right) = (side(delta), side(-delta));
                if left == right {
                    continue;
                }
                if left * right != 0 {
                    return Err("non-manifold edge contact in composition".into());
                }
                let point = |v| lift(xy(local(face.f, advance(origin, d, v))), face.d);
                let e = Edge::line(point(w[0]), point(w[1]));
                let edge = if left == 0 { e.rev() } else { e };
                if seen.insert(edge.pair()) {
                    result[usize::from(left + right > 0)].push(edge)
                }
            }
        }
        Ok(result)
    }
}

// A complete round can only enter across a normal plane. Clip every
// polygon face to the axial slab before testing its distance to the axis.
fn guard(a: &Leaf, b: &Leaf) -> Result<()> {
    let fail = || {
        format!("{} and {}: circular walls require whole sections. Keep clear of side edges and use perpendicular entry faces. For a cross-drilled hub start with one cylinder and subtract smaller through cylinders",a.name,b.name)
    };
    let axis = a.frame.axes[2];
    if b.radius > 0. {
        let other = b.frame.axes[2];
        let gap = |n: Point| {
            let range = |s: &Leaf| {
                let x = dot3(s.point([0.; 2], 0), n);
                let y = dot3(s.point([0.; 2], 1), n);
                let r = s.radius * magnitude(cross3(n, s.frame.axes[2]));
                (x.min(y) - r, x.max(y) + r)
            };
            let (x, y) = range(a);
            let (u, v) = range(b);
            x > v + EPS || u > y + EPS
        };
        let diff = sub3(b.frame.origin, a.frame.origin);
        let cross = cross3(axis, other);
        if magnitude(cross) < 1e-10 {
            let distance = magnitude(cross3(diff, axis));
            if distance < EPS
                || distance > a.radius + b.radius + EPS
                || distance + EPS < (a.radius - b.radius).abs()
                || gap(axis)
            {
                return Ok(());
            }
        } else if gap(axis) || gap(other) || gap(normalized(cross)) {
            return Ok(());
        }
        return Err(fail());
    }
    let test = |mut poly: Vec<Point>, normal: Point| -> Result<()> {
        for (z, sign) in [(a.z[0], 1.), (a.z[1], -1.)] {
            let mut cut = vec![];
            for (&p, &q) in poly.iter().zip(poly.iter().cycle().skip(1)) {
                let (x, y) = ((p[2] - z) * sign, (q[2] - z) * sign);
                if x >= 0. {
                    cut.push(p)
                }
                if (x < 0.) != (y < 0.) {
                    cut.push(advance(p, sub3(q, p), x / (x - y)))
                }
            }
            poly = cut;
        }
        let points = poly.into_iter().map(xy).collect::<Vec<_>>();
        if magnitude(cross3(normal, axis)) > 1e-10 && arrange::contains(&points, [0.; 2]) {
            return Err(fail());
        }
        for (p, q) in edges(&points) {
            let d = sub(q, p);
            let t = if p == q {
                0.
            } else {
                (-dot(p, d) / dot(d, d)).clamp(0., 1.)
            };
            if norm(p).min(norm([p[0] + d[0] * t, p[1] + d[1] * t])) <= a.radius + EPS {
                return Err(fail());
            }
        }
        Ok(())
    };
    let point = |p, k| local(a.frame, b.point(p, k));
    for k in 0..2 {
        test(
            b.poly.iter().map(|&p| point(p, k)).collect(),
            b.frame.axes[2],
        )?
    }
    for (p, q) in edges(&b.poly) {
        let [x, y] = unit(sub(q, p));
        test(
            vec![point(p, 0), point(q, 0), point(q, 1), point(p, 1)],
            b.frame.vector([y, -x, 0.]),
        )?;
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Composite {
    pub(crate) clip: Option<Box<drill::clip::Clip>>,
    pub(crate) exit: Option<drill::exit::Exit>,
    pub(crate) bores: Vec<drill::Bore>,
    pub(crate) patches: Vec<(Frame, Boundary)>,
    pub(crate) volume: f64,
    pub(crate) radius: f64,
    pub(crate) extent: f64,
    pub height: [f64; 2],
    plan: Vec<(Boolean, Operand)>,
}
impl Composite {
    pub fn operations(&self) -> Vec<String> {
        fn visit(s: &Steps, out: &mut Vec<String>) {
            for (op, x) in s {
                out.push(format!("{op:?} {}", x.name));
                if let Profile::Compose(steps) = &x.profile {
                    visit(steps, out)
                }
            }
        }
        let mut out = vec![];
        visit(&self.plan, &mut out);
        for b in &self.bores {
            if let Some(rim) = b.finish {
                out.push(format!(
                    "{} {} {} {}mm",
                    if rim.round { "Fillet" } else { "Chamfer" },
                    b.name,
                    ["entry", "exit"][rim.side],
                    rim.size
                ));
            }
        }
        out
    }
    pub(crate) fn resolve(steps: &Steps) -> Result<Self> {
        let mut g = Program::default();
        let mut budget = MAX_NODES;
        g.compile(steps, IDENTITY, &mut budget)?;
        let mut model = Self {
            patches: vec![],
            clip: None,
            exit: None,
            bores: vec![],
            volume: 0.,
            radius: 0.,
            extent: 0.,
            height: [f64::INFINITY, f64::NEG_INFINITY],
            plan: steps.to_vec(),
        };
        // The layered arrangement also handles openings through sides and
        // overlapping circular cuts. Feed it the same ordered material test.
        if g.leaves.iter().any(|l| l.radius > 0.)
            && g.leaves.iter().all(|l| norm(xy(l.frame.axes[2])) < 1e-12)
        {
            let b = arrange::aligned(&g.leaves, |p| g.solid(p))?;
            model.volume = b.volume;
            model.height = b.z_range().into();
            model.radius = b.scales.iter().map(|&(_, r, _)| r).fold(0., f64::max);
            model.extent = b.extent();
            model.patches.push((IDENTITY, b));
            return Ok(model);
        }
        if steps.len() > 1
            && steps
                .iter()
                .all(|(_, s)| matches!(s.profile, Profile::Cylinder { .. }))
            && steps[2..].iter().all(|(op, _)| *op == Boolean::Subtract)
        {
            let crosses =
                |l: &Leaf| magnitude(cross3(g.leaves[0].frame.axes[2], l.frame.axes[2])) > 1e-10;
            match steps[1].0 {
                Boolean::Intersect if crosses(&g.leaves[1]) => {
                    return drill::barrel(model, &g.leaves)
                }
                Boolean::Subtract if g.leaves[1..].iter().any(crosses) => {
                    return drill::round_stock(model, &g.leaves)
                }
                _ => {}
            }
        }
        for l in g.leaves.iter().filter(|s| s.radius > 0.) {
            for other in &g.leaves {
                if !std::ptr::eq(l, other) {
                    if let Err(reason) = guard(l, other) {
                        return drill::resolve(steps, &g, reason);
                    }
                }
            }
        }
        let mut lines = g
            .planes
            .iter()
            .map(|p| g.lines(p))
            .collect::<Result<Vec<_>>>()?;
        let mut circles = BTreeSet::new();
        for l in g.leaves.iter().filter(|s| s.radius > 0.) {
            let f = basis(l.frame.axes[2]);
            let n = f.axes[2];
            let center = xy(local(f, l.frame.origin));
            let r = l.radius;
            let circle = Circle { center, radius: r };
            if !circles.insert((key(n), key(lift(center, r)))) {
                continue;
            }
            model.radius = model.radius.max(r);
            let mut levels = g
                .planes
                .iter()
                .enumerate()
                .filter(|(_, s)| magnitude(sub3(s.normal(), n)) < 1e-10)
                .map(|(i, s)| (s.d, i))
                .collect::<Vec<_>>();
            levels.sort_by(|a, b| a.0.total_cmp(&b.0));
            // A generator outside its finite support can coincide with an
            // unrelated flat or round surface along the same infinite line.
            let spans = g
                .leaves
                .iter()
                .filter(|s| {
                    s.radius == r
                        && magnitude(cross3(n, s.frame.axes[2])) < 1e-10
                        && norm(sub(xy(local(f, s.frame.origin)), center)) < EPS
                })
                .map(|s| {
                    let mut zs = [0, 1].map(|i| dot3(n, s.point([0.; 2], i)));
                    zs.sort_by(f64::total_cmp);
                    zs
                })
                .collect::<Vec<_>>();
            let point = |z, h| f.point([center[0] + r + h, center[1], z]);
            let mut wall = Boundary::default();
            let mut start = 0.;
            let mut last = 0;
            for (j, &(z, id)) in levels.iter().enumerate() {
                let side = |h| g.facing(point(z, h), n, PROBE);
                let (a, b) = (side(-PROBE), side(PROBE));
                if a * b < 0 {
                    return Err("non-manifold circular contact".into());
                }
                let sign = levels.get(j + 1).map_or(0, |(hi, _)| {
                    let mid = (z + hi) / 2.;
                    if spans.iter().any(|&[lo, hi]| mid > lo && mid < hi) {
                        g.facing(point(mid, 0.), f.axes[0], PROBE)
                    } else {
                        0
                    }
                });
                if sign == last {
                    continue;
                }
                if a == b {
                    return Err(format!(
                        "{}: unsupported circular junction at {z} mm",
                        l.name
                    ));
                }
                for k in 0..4 {
                    let arc = |v| circle.arc(&[k as f64 * TAU / 4., (k + 1) as f64 * TAU / 4.], v);
                    let e = arc(z);
                    lines[id][usize::from(a + b > 0)].push(if a != 0 { e } else { e.rev() });
                    if last != 0 && k % 2 == 0 {
                        // Close cap nesting with quadrants. Export only two half-walls.
                        let half =
                            |v| circle.arc(&[k as f64 * TAU / 4., (k + 2) as f64 * TAU / 4.], v);
                        let strip =
                            [half(start), half(z)].map(|s| if last > 0 { s } else { s.rev() });
                        let ends = strip.iter().flat_map(|e| [key(e.a), key(e.b)]).collect();
                        wall.wall(&strip, &ends, None);
                    }
                }
                if last != 0 {
                    model.volume += last as f64 * TAU * r * r * (z - start) / 3.
                }
                last = sign;
                start = z;
            }
            if !wall.faces.is_empty() {
                model.patches.push((f, wall))
            }
        }
        for (s, sides) in g.planes.iter().zip(lines) {
            let mut patch = Boundary::default();
            for (up, rim) in [false, true].into_iter().zip(sides) {
                if rim.is_empty() {
                    continue;
                }
                let area = rim.iter().map(|e| e.area()).sum::<f64>() / 2.;
                model.volume += if up { area } else { -area } * s.d / 3.;
                cap::close(&mut patch, rim, up)?;
            }
            if !patch.faces.is_empty() {
                model.patches.push((s.f, patch))
            }
        }
        model.finish()?;
        Ok(model)
    }
    fn finish(&mut self) -> Result<()> {
        // Remove plane subdivisions only where both adjacent faces agree.
        let mut degree = BTreeMap::new();
        let mut radial = BTreeMap::<_, BTreeSet<i64>>::new();
        for (frame, b) in &self.patches {
            for e in b.faces.iter().flat_map(|f| f.rings.iter().flatten()) {
                if e.angle != 0. {
                    let r = norm(sub(xy(e.a), e.center));
                    let radii = radial
                        .entry((key(frame.axes[2]), key(lift(e.center, 0.))))
                        .or_default();
                    radii.insert(key([r, 0., 0.])[0]);
                }
                *degree.entry(key(frame.point(e.a))).or_insert(0usize) += 1;
            }
        }
        // Independent rings can use their own chord budget unless even the
        // coarsest allowed inscribed 12-gon risks touching its inner neighbor.
        radial.retain(|_, rs| {
            rs.iter()
                .zip(rs.iter().skip(1))
                .any(|(&a, &b)| a as f64 >= b as f64 * (TAU / 24.).cos())
        });
        for (frame, b) in &mut self.patches {
            let mut local = BTreeMap::new();
            for e in b.faces.iter().flat_map(|f| f.rings.iter().flatten()) {
                let p = frame.point(e.a);
                local.insert(
                    key(e.a),
                    if e.angle != 0. && (e.a[1] - e.center[1]).abs() > EPS {
                        2
                    } else {
                        degree[&key(p)]
                    },
                );
                self.extent = self.extent.max(p[0].abs());
                self.height[0] = self.height[0].min(p[2]);
                self.height[1] = self.height[1].max(p[2]);
                if e.angle != 0. {
                    let r = norm(sub(xy(e.a), e.center));
                    let c = frame.point(lift(e.center, e.a[2]));
                    let span = |i: usize| r * frame.axes[0][i].hypot(frame.axes[1][i]);
                    self.extent = self.extent.max(c[0].abs() + span(0));
                    self.height[0] = self.height[0].min(c[2] - span(2));
                    self.height[1] = self.height[1].max(c[2] + span(2));
                    if radial.contains_key(&(key(frame.axes[2]), key(lift(e.center, 0.))))
                        && !b.scales.iter().any(|&(v, _, _)| v == e.center)
                    {
                        b.scales.push((e.center, self.radius, false))
                    }
                }
            }
            for ring in b.faces.iter_mut().flat_map(|f| &mut f.rings) {
                regions::combine(ring, &local)
            }
        }
        check_shell(
            self.volume,
            self.patches
                .iter()
                .flat_map(|(f, b)| b.faces.iter().map(|s| (*f, s))),
        )
    }
    pub(crate) fn is_barrel(&self) -> bool {
        self.bores
            .first()
            .is_some_and(|b| b.role == drill::WallRole::EndWall)
    }
    // A spatial shell needs at least two distinct supporting patches.
    // A single patch stores an entire layered body in the design frame.
    pub(crate) fn layered(&self) -> Option<&Boundary> {
        match &self.patches[..] {
            [(_, b)] => Some(b),
            _ => None,
        }
    }
    pub(crate) fn mesh(&self, quality: Resolution, mode: crate::mesh::Sampling) -> Result<Mesh> {
        let compact = mode == crate::mesh::Sampling::Compact;
        let rings = mode == crate::mesh::Sampling::Contour;
        if self.exit.is_some() || !self.bores.is_empty() {
            return drill::mesh(self, quality, compact || rings, rings);
        }
        if let Some(b) = self.layered() {
            return if rings {
                b.grouped_mesh(quality, Some(mode))
            } else if compact {
                b.grouped_mesh(quality, None)
            } else {
                b.mesh(quality)
            };
        }
        let mut mesh = Mesh::default();
        let mut ids = BTreeMap::new();
        for (frame, b) in &self.patches {
            // Both layouts share the analytic seams. Only the shared grid
            // needs to keep all four cardinal points.
            let m = b
                .sample_faces(
                    quality,
                    false,
                    Some(mode),
                    rings,
                    None,
                    b.faces.iter().map(|face| (face, &face.rings)),
                )
                .map_err(|e| {
                    format!(
                        "{e} in plane normal {:?} at {} mm",
                        frame.axes[2], b.faces[0].rings[0][0].a[2]
                    )
                })?;
            let remap = m
                .vertices
                .into_iter()
                .map(|p| {
                    let p = frame.point(p);
                    *ids.entry(key(p)).or_insert_with(|| {
                        mesh.vertices.push(p);
                        mesh.vertices.len() as u32 - 1
                    })
                })
                .collect::<Vec<_>>();
            mesh.faces.extend(
                m.faces
                    .into_iter()
                    .map(|tri| tri.map(|i| remap[i as usize])),
            );
        }
        Ok(mesh)
    }
}
