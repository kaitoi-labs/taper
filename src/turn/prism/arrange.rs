mod bores;
mod roll;
mod web;
use super::{
    circles::{split_pair, Circle, Grid},
    *,
};
pub(crate) use roll::{fit_roll, roll};
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Stock,
    Cavity,
    Join,
    Cut,
}
struct Tool {
    name: String,
    role: Role,
    z: [f64; 2],
    outline: Vec<V>,
    bounds: [f64; 2],
    circle: Option<Circle>,
    // Chord index and its exact replacement arc.
    corners: Vec<(usize, Circle)>,
}
impl Tool {
    fn fillet(&mut self, radii: [f64; 4]) -> Result<()> {
        // Order starts at +X,+Y and runs counterclockwise. Store
        // tangent points on each side, but expose only the arc joining them.
        let o = &self.outline;
        if o.len() != 4 || edges(o).any(|(a, b)| a[0] != b[0] && a[1] != b[1]) {
            return Err(format!(
                "{}: fillet needs an axis-aligned rectangle",
                self.name
            ));
        }
        let [x, y] = o[0];
        let [u, v] = o[2];
        let span = (x - u).abs().min((y - v).abs());
        let mut outline = Vec::with_capacity(8);
        for (i, (a, b)) in [(1., 1.), (-1., 1.), (-1., -1.), (1., -1.)]
            .into_iter()
            .enumerate()
        {
            let r = radii[i];
            let p = [
                if a > 0. { x.max(u) } else { x.min(u) },
                if b > 0. { y.max(v) } else { y.min(v) },
            ];
            if r == 0. {
                outline.push(p);
                continue;
            }
            if span - 2. * r < 0.001 - EPS {
                return Err(format!(
                    "{}: leave 1 um beyond two fillet radii in each plan dimension",
                    self.name
                ));
            }
            let center = [p[0] - a * r, p[1] - b * r];
            self.corners
                .push((outline.len(), Circle { center, radius: r }));
            let mut ends = [[p[0], center[1]], [center[0], p[1]]];
            if i % 2 == 1 {
                ends.reverse()
            }
            outline.extend(ends);
        }
        self.outline = outline;
        Ok(())
    }
    // For a turn through angle a, the tangent points sit r*tan(|a|/2)
    // from the vertex. The same construction handles inside corners.
    fn round_profile(&mut self, r: f64) -> Result<()> {
        let o = &self.outline;
        let n = o.len();
        let mut outline = Vec::with_capacity(n * 2);
        let mut trims = vec![];
        for (i, &p) in o.iter().enumerate() {
            let a = unit(sub(p, o[(i + n - 1) % n]));
            let b = unit(sub(o[(i + 1) % n], p));
            let turn = cross(a, b).atan2(dot(a, b));
            let t = r * (turn.abs() / 2.).tan();
            if t < EPS || t >= norm(sub(o[(i + 1) % n], p)) {
                return Err(format!(
                    "round at corner {} has no room for tangency. Check short edges and nearly straight turns",
                    i + 1
                ));
            }
            let shift = |v: V, d: f64| [p[0] + v[0] * d, p[1] + v[1] * d];
            let start = shift(a, -t);
            let center = sub(start, [a[1] * r.copysign(turn), -a[0] * r.copysign(turn)]);
            self.corners
                .push((outline.len(), Circle { center, radius: r }));
            outline.extend([start, shift(b, t)]);
            trims.push(t);
        }
        // The arc stays within the trimmed triangle. Keep each corner
        // clear of remote edges and of the next corner on its edge.
        for (i, (a, b)) in edges(o).enumerate() {
            let v = sub(b, a);
            let size = norm(v);
            if size - trims[i] - trims[(i + 1) % n] < 0.001 - EPS {
                return Err(format!(
                    "round consumes edge {}. Use a radius below {:.6} mm or lengthen the edge",
                    i + 1,
                    r * (size - 0.001) / (trims[i] + trims[(i + 1) % n])
                ));
            }
            for (j, &p) in o.iter().enumerate() {
                if j == i || j == (i + 1) % n {
                    continue;
                }
                let t = (dot(sub(p, a), v) / dot(v, v)).clamp(0., 1.);
                if norm(sub(p, [a[0] + t * v[0], a[1] + t * v[1]])) <= trims[j] + EPS {
                    return Err(format!(
                        "round at corner {} too close to edge {}",
                        j + 1,
                        i + 1
                    ));
                }
            }
        }
        self.outline = outline;
        Ok(())
    }
    fn disk(
        name: &str,
        role: Role,
        z: [Length; 2],
        center: [Length; 2],
        diameter: Length,
    ) -> Result<Self> {
        let z = z.map(Length::mm);
        let center = center.map(Length::mm);
        let radius = diameter.mm() / 2.;
        if radius < 0.0005 || z[1] - z[0] < 0.001 - EPS {
            return Err(format!(
                "{name}: diameter and height must each be at least 0.001 mm. Got low={} mm, high={} mm, x={} mm, y={} mm, diameter={} mm",
                z[0], z[1], center[0], center[1], diameter.mm()
            ));
        }
        Ok(Self::circle(name, role, z, center, radius))
    }
    fn circle(name: &str, role: Role, z: [f64; 2], center: V, radius: f64) -> Self {
        let d = norm(center);
        Self {
            name: name.into(),
            role,
            z,
            outline: vec![],
            corners: vec![],
            circle: Some(Circle { center, radius }),
            bounds: [(d - radius).max(0.), d + radius],
        }
    }
    fn curved(&self, index: usize) -> bool {
        self.corners.iter().any(|v| v.0 == index)
    }
    fn contains(&self, p: V) -> bool {
        match self.circle {
            Some(c) => norm(sub(p, c.center)) < c.radius,
            // Crossing a circular segment toggles the chordal polygon.
            // This adds convex corners and removes reentrant ones.
            None => self
                .corners
                .iter()
                .fold(contains(&self.outline, p), |inside, &(i, c)| {
                    let a = sub(self.outline[i], c.center);
                    let b = sub(self.outline[i + 1], c.center);
                    let q = sub(p, c.center);
                    inside
                        ^ (dot(q, q) < c.radius * c.radius
                            && dot(sub(q, a), [a[0] + b[0], a[1] + b[1]]) > 0.)
                }),
        }
    }
    fn polygon(name: &str, role: Role, z: [Length; 2], outline: &[[Length; 2]]) -> Result<Self> {
        if role != Role::Stock && outline.len() > MAX_CORNERS {
            return Err(format!("{name}: at most {MAX_CORNERS} prism corners"));
        }
        Self::new(
            name,
            role,
            z.map(Length::mm),
            outline.iter().map(|p| p.map(Length::mm)).collect(),
        )
    }
    fn new(name: &str, role: Role, z: [f64; 2], mut outline: Vec<V>) -> Result<Self> {
        if !(3..=MAX_STOCK).contains(&outline.len())
            || outline
                .iter()
                .enumerate()
                .any(|(i, p)| outline[..i].contains(p))
            || z[1] - z[0] < 0.001 - EPS
        {
            return Err(format!("{name}: require 3 to {MAX_STOCK} distinct corners and increasing heights at least 0.001 mm apart"));
        }
        if edges(&outline).map(|(a, b)| cross(a, b)).sum::<f64>() < 0. {
            outline.reverse()
        }
        let mut near = f64::INFINITY;
        let mut far: f64 = 0.;
        for (i, (a, b)) in edges(&outline).enumerate() {
            let v = sub(b, a);
            if norm(v) < 0.001 - EPS
                || cross(v, sub(outline[(i + 2) % outline.len()], b)).abs() <= EPS * norm(v)
            {
                return Err(format!(
                    "{name}: edge {} is too short or collinear with the next edge",
                    i + 1
                ));
            }
            let t = (-dot(a, v) / dot(v, v)).clamp(0., 1.);
            near = near.min(norm([a[0] + t * v[0], a[1] + t * v[1]]));
            far = far.max(norm(a));
            crate::turn::check_crossings(&outline, i, 0.).map_err(|e| format!("{name}: {e}"))?;
        }
        if contains(&outline, [0., 0.]) {
            near = 0.
        }
        Ok(Self {
            name: name.into(),
            role,
            z,
            outline,
            bounds: [near, far],
            corners: vec![],
            circle: None,
        })
    }
}
// Half-open spans count a vertex once even when the horizontal ray
// passes through an inside corner. Probes lie on either side of each edge.
pub(super) fn contains(outline: &[V], p: V) -> bool {
    edges(outline).fold(false, |inside, (a, b)| {
        inside
            ^ ((a[1] > p[1]) != (b[1] > p[1])
                && (cross(sub(b, a), sub(p, a)) > 0.) == (b[1] > a[1]))
    })
}
pub(super) fn sort(values: &mut Vec<f64>) {
    values.sort_by(f64::total_cmp);
    values.dedup_by(|a, b| (*a - *b).abs() < EPS);
}
fn at(b: Band, z: f64) -> f64 {
    if z == b.a[1] {
        b.a[0]
    } else if z == b.b[1] {
        b.b[0]
    } else {
        b.radius(z)
    }
}
struct Outline {
    sides: Vec<(usize, Edge)>,
    angles: Vec<f64>,
    scales: Vec<(V, f64, bool)>,
}
// An arc shorter than a half-turn is the intersection of two half-planes.
fn reaches(span: Option<[V; 2]>, p: V, margin: f64) -> bool {
    span.is_none_or(|[a, b]| cross(a, p) >= -margin - EPS && cross(p, b) >= -margin - EPS)
}
fn split(tools: &[Tool], bands: &[Band]) -> Result<Outline> {
    let mut sides = vec![];
    let stock_radius = bands
        .iter()
        .flat_map(|b| [b.a[0], b.b[0]])
        .fold(0., f64::max);
    let mut grids = vec![Grid::new([0.; 2], stock_radius, 0)];
    let mut disks = vec![];
    for (i, t) in tools.iter().enumerate() {
        for (c, span) in t
            .circle
            .into_iter()
            .map(|c| (c, None))
            .chain(t.corners.iter().map(|&(j, c)| {
                let mut span = [j, j + 1].map(|k| unit(sub(t.outline[k], c.center)));
                if cross(span[0], span[1]) < 0. {
                    span.reverse()
                }
                (c, Some(span))
            }))
        {
            let g = grids
                .iter()
                .position(|v| v.center == c.center)
                .unwrap_or_else(|| {
                    grids.push(Grid::new(c.center, c.radius, grids.len()));
                    grids.len() - 1
                });
            grids[g].radius = grids[g].radius.max(c.radius);
            if let Some(ends) = span {
                grids[g]
                    .angles
                    .extend(ends.map(|[x, y]| y.atan2(x).rem_euclid(TAU)));
            }
            disks.push((i, g, c, span));
        }
    }
    for (i, t) in tools.iter().enumerate() {
        let mut radii = vec![];
        for &b in bands {
            let lo = t.z[0].max(b.a[1].min(b.b[1]));
            let hi = t.z[1].min(b.a[1].max(b.b[1]));
            if lo >= hi {
                continue;
            }
            // The tool must leave the full radial interval of the arc
            // unchanged. Only then can the sweep use its chord for incidence.
            if b.center.is_some() {
                let inner = b.a[0].min(b.b[0]);
                let outer = b.a[0].max(b.b[0]);
                if t.bounds[1] >= inner - EPS && t.bounds[0] <= outer + EPS {
                    return Err(format!("{}: keep the tool clear of the rounded rim between radii {inner} and {outer} mm",t.name));
                }
                radii.push((0, if t.bounds[1] < inner { inner } else { outer }, None));
                continue;
            }
            let (a, c) = (at(b, lo), at(b, hi));
            if a.min(c) > t.bounds[1] + EPS || a.max(c) < t.bounds[0] - EPS {
                // A bore just inside the wall can still cross a coarse chord.
                if t.circle.is_some() && a == c {
                    radii.push((0, a, None));
                }
                continue;
            }
            if b.a[0] != b.b[0] {
                return Err(format!(
                    "{}: a vertical prism cannot intersect a sloping band. Tool z={}..{} mm. Height overlap with the slope is z={lo}..{hi} mm. Limit contact to a constant-radius wall or move the XY outline clear of the slope. For a fixed top at {} mm, lower Z = top - thickness",
                    t.name, t.z[0], t.z[1], t.z[1]
                ));
            }
            radii.push((0, a, None))
        }
        for &(j, g, c, q) in &disks {
            if i == j {
                continue;
            }
            if t.circle.is_none() || j < i {
                radii.push((g, c.radius, q));
            }
        }
        for &(_, g, c, q) in disks.iter().filter(|d| d.0 == i) {
            for &(h, r, v) in &radii {
                let other = grids[h].center;
                if reaches(q, sub(other, c.center), r) && reaches(v, sub(c.center, other), c.radius)
                {
                    split_pair(&mut grids, (g, c.radius), (h, r));
                }
            }
        }
        for (index, (a, b)) in edges(&t.outline).enumerate() {
            if t.curved(index) {
                continue;
            }
            let d = unit(sub(b, a));
            let length = norm(sub(b, a));
            let point = |u: f64| [a[0] + u * d[0], a[1] + u * d[1]];
            let mut times = vec![0., length];
            let mut mark = |x: f64| {
                if x > EPS && x < length - EPS {
                    times.push(x);
                }
            };
            for (j, other) in tools.iter().enumerate() {
                if i == j {
                    continue;
                }
                for (index, (p, q)) in edges(&other.outline).enumerate() {
                    if other.curved(index) {
                        continue;
                    }
                    let w = sub(q, p);
                    let den = cross(d, w);
                    if den.abs() < 1e-12 {
                        if cross(d, sub(p, a)).abs() < EPS {
                            mark(dot(d, sub(p, a)));
                            mark(dot(d, sub(q, a)));
                        }
                    } else {
                        let k = cross(sub(p, a), d) / den;
                        if (-1e-10..=1. + 1e-10).contains(&k) {
                            mark(cross(sub(p, a), w) / den)
                        }
                    }
                }
            }
            for &(g, r, q) in &radii {
                let grid = &mut grids[g];
                let local = sub(a, grid.center);
                let x = -dot(local, d);
                let dist = cross(local, d).abs();
                if dist > r + EPS {
                    continue;
                }
                let depth = ((r - dist) * (r + dist)).max(0.).sqrt();
                for u in [x - depth, x + depth] {
                    if (-EPS..=length + EPS).contains(&u)
                        && reaches(q, sub(point(u), grid.center), 0.)
                    {
                        // Keep a true tangent as one split. A cut can remove
                        // the entire contact. Exposed pinches are rejected
                        // when checking the remaining rings and vertex fans.
                        if dist - r > 32. * f64::EPSILON * r {
                            return Err(format!("{}: unresolved near-tangent prism edge", t.name));
                        }
                        mark(u);
                        let [x, y] = sub(point(u), grid.center);
                        grid.angles.push(y.atan2(x).rem_euclid(TAU));
                    }
                }
            }
            sort(&mut times);
            for w in times.windows(2) {
                let (p, q) = (point(w[0]), point(w[1]));
                sides.push((i, Edge::line(lift(p, 0.), lift(q, 0.))));
                for &(g, r, _) in &radii {
                    grids[g].protect(r, p, q, point((w[0] + w[1]) * 0.5));
                }
            }
        }
    }
    for g in &mut grids {
        g.finish();
    }
    circles::align(&mut grids);
    for (i, g, c, span) in disks {
        sides.extend(
            grids[g]
                .angles
                .windows(2)
                .filter(|w| {
                    let (s, t) = ((w[0] + w[1]) * 0.5).sin_cos();
                    reaches(span, [t, s], 0.)
                })
                .map(|w| (i, c.arc(w, 0.))),
        );
    }
    Ok(Outline {
        sides,
        scales: grids
            .iter()
            .map(|g| (g.center, g.radius, g.refine))
            .collect(),
        angles: grids.swap_remove(0).angles,
    })
}

#[derive(Default)]
struct Slice<'a> {
    outer: Option<Band>,
    inner: Option<Band>,
    tools: Vec<&'a Tool>,
    ordered: Option<(&'a dyn Fn(Point) -> bool, f64)>,
}
impl Slice<'_> {
    fn solid(&self, p: V, z: f64) -> bool {
        // At an interface, each slice must probe its own open interval.
        if let Some((inside, mid)) = self.ordered {
            return inside(lift(p, mid));
        }
        self.except(p, z, None)
    }
    fn except(&self, p: V, z: f64, skip: Option<&str>) -> bool {
        let r = norm(p);
        let mut yes =
            self.outer.is_some_and(|b| r < at(b, z)) && self.inner.is_none_or(|b| r > at(b, z));
        for t in &self.tools {
            if skip != Some(t.name.as_str()) && t.contains(p) {
                // The two stock outlines precede all tools. Only a named
                // cut has priority over every join, regardless of order.
                yes = match t.role {
                    Role::Cut => return false,
                    Role::Cavity => false,
                    Role::Stock | Role::Join => true,
                };
            }
        }
        yes
    }
}
fn caps(before: &Slice, after: &Slice, boundary: Ring, body: &mut Boundary) -> Result<()> {
    let mut rims = [vec![], vec![]];
    for edge in boundary {
        let filled = |side| {
            let p = edge.probe(side);
            (before.solid(p, edge.a[2]), after.solid(p, edge.a[2]))
        };
        match (filled(1e-6), filled(-1e-6)) {
            ((true, false), (a, b)) if a == b => rims[1].push(edge),
            ((a, b), (false, true)) if a == b => rims[0].push(edge.rev()),
            _ => return Err("coincident edges or ambiguous prism transition".into()),
        }
    }
    for (i, ring) in rims.into_iter().enumerate() {
        super::cap::close(body, ring, i == 1)?
    }
    Ok(())
}

pub(super) fn footprint(blank: &Blank) -> Result<(Vec<V>, [f64; 2])> {
    let t = layers(blank)?.remove(0);
    Ok((t.outline, t.z))
}
fn layers(blank: &Blank) -> Result<Vec<Tool>> {
    match blank {
        Blank::Filleted { size, .. } => layers(&Blank::Box {
            size: *size,
            bevel: Length::default(),
            hollow: None,
        }),
        Blank::Rounded { size, radius } => {
            let [w, d, h] = size.map(Length::mm);
            let r = radius.mm();
            Ok(vec![Tool::new(
                "<stock>",
                Role::Stock,
                [0., h],
                crate::outline::rectangle(-w / 2. + r, w / 2. - r, d - 2. * r, 0., 0.),
            )?])
        }
        Blank::RoundedPolygon {
            heights,
            outline,
            radius,
        } => {
            let mut t = Tool::polygon("<stock>", Role::Stock, *heights, outline)?;
            t.round_profile(radius.positive("round")?.mm())?;
            Ok(vec![t])
        }
        Blank::Polygon { heights, outline } => Ok(vec![Tool::polygon(
            "<stock>",
            Role::Stock,
            *heights,
            outline,
        )?]),
        Blank::Box {
            size,
            bevel,
            hollow,
        } => {
            let [w, d, h] = crate::outline::box_size(*size, *bevel)?;
            let rect = |wall: f64, b: f64| {
                crate::outline::rectangle(wall - w / 2., w / 2. - wall, d - 2. * wall, b, b)
            };
            let mut base = vec![Tool::new(
                "<stock>",
                Role::Stock,
                [0., h],
                rect(0., bevel.mm()),
            )?];
            if let Some(cavity) = hollow {
                if bevel.mm() != 0. {
                    return Err("a hollow box cannot also use a bevel".into());
                }
                let [wall, z] = crate::turn::wall::cavity(w / 2., d / 2., h, *cavity)?;
                base.push(Tool::new("<cavity>", Role::Cavity, [z, h], rect(wall, 0.))?);
            }
            Ok(base)
        }
    }
}
pub(super) fn construct(body: &mut Boundary, bands: &[Band], stock: Option<&Blank>) -> Result<()> {
    let mut tools = stock.map(layers).transpose()?.unwrap_or_default();
    let first = tools.len();
    for (k, p) in &body.tools {
        if !crate::design::valid_name(k) {
            return Err(format!("invalid prism name {k}"));
        }
        let role = if p.add { Role::Join } else { Role::Cut };
        tools.push(match &p.outline {
            Footprint::Web { end, width, radius } if p.add && stock.is_none() => {
                Tool::web(k, p.heights, *end, *width, *radius, bands)?
            }
            Footprint::Web { .. } => {
                return Err(format!("{k}: joinWeb requires a cylindrical outside wall"))
            }
            Footprint::Polygon(poly) => Tool::polygon(k, role, p.heights, poly)?,
            Footprint::Disk { center, diameter } => {
                Tool::disk(k, role, p.heights, *center, *diameter)?
            }
        });
    }
    if body.tools.len() > MAX_TOOLS {
        bores::prepare(&mut tools[first..], bands, stock)?;
    }
    if tools[first..]
        .iter()
        .map(|tool| tool.outline.len())
        .sum::<usize>()
        > TOOL_CORNERS
    {
        return Err(format!(
            "at most {TOOL_CORNERS} polygon corners across all tools"
        ));
    }
    if let Some(Blank::Filleted { radii, .. }) = stock {
        let mut selected = vec![[0.; 4]; tools.len()];
        for (path, r) in radii {
            let (owner, corner) = path.split_once('.').unwrap_or(("<stock>", path));
            let id = tools
                .iter()
                .position(|t| t.name == owner)
                .ok_or_else(|| format!("unknown fillet target {owner}"))?;
            let q = CORNERS
                .iter()
                .position(|&c| c == corner)
                .ok_or_else(|| format!("unknown corner {corner}. Use {}", CORNERS.join(", ")))?;
            selected[id][q] = r.positive("fillet radius")?.mm();
        }
        for (tool, r) in tools.iter_mut().zip(selected) {
            if r != [0.; 4] {
                tool.fillet(r)?
            }
        }
    }
    let scales = super::tool_radius(&body.tools) > 0.
        || matches!(
            stock,
            Some(Blank::Filleted { .. } | Blank::RoundedPolygon { .. })
        );
    sweep(body, bands, &tools, first, scales, None)
}

pub(super) fn aligned(
    leaves: &[super::compose::Leaf],
    inside: impl Fn(Point) -> bool,
) -> Result<Boundary> {
    let mut body = Boundary::default();
    let mut tools = vec![];
    for leaf in leaves {
        let mut z = [0, 1].map(|k| leaf.point([0.; 2], k)[2]);
        z.sort_by(f64::total_cmp);
        tools.push(if leaf.radius > 0. {
            Tool::circle(
                &leaf.name,
                Role::Stock,
                z,
                xy(leaf.point([0.; 2], 0)),
                leaf.radius,
            )
        } else {
            Tool::new(
                &leaf.name,
                Role::Stock,
                z,
                leaf.poly.iter().map(|&v| xy(leaf.point(v, 0))).collect(),
            )?
        });
    }
    if tools.iter().map(|t| t.outline.len()).sum::<usize>() > TOOL_CORNERS {
        return Err("too many aligned solid corners".into());
    }
    sweep(&mut body, &[], &tools, tools.len(), true, Some(&inside))?;
    body.check()?;
    Ok(body)
}

fn sweep(
    body: &mut Boundary,
    bands: &[Band],
    tools: &[Tool],
    first: usize,
    scales: bool,
    ordered: Option<&dyn Fn(Point) -> bool>,
) -> Result<()> {
    let mut heights = bands
        .iter()
        .flat_map(|b| [b.a[1], b.b[1]])
        .chain(tools.iter().flat_map(|t| t.z))
        .collect::<Vec<_>>();
    sort(&mut heights);
    let map = split(tools, bands)?;
    if scales {
        body.scales = map.scales;
    }
    if (map.sides.len() + 2 * map.angles.len()) * heights.len() > 48_000 {
        return Err("prism arrangement budget exceeded".into());
    }
    let mut live = BTreeSet::new();
    let mut before = Slice::default();
    let mut top = Ring::new();
    let mut columns: Vec<(Ring, Option<Band>)> = vec![];
    let mut previous: BTreeMap<Pair, (usize, Option<Band>)> = BTreeMap::new();
    for zs in heights.windows(2) {
        let (lo, hi) = (zs[0], zs[1]);
        let z = (lo + hi) * 0.5;
        let active = |t: &Tool| t.z[0] < z && t.z[1] > z;
        let mut after = Slice {
            tools: tools.iter().filter(|t| active(t)).collect(),
            ordered: ordered.map(|inside| (inside, z)),
            ..Default::default()
        };
        for &b in bands {
            if b.a[1].min(b.b[1]) < z && z < b.a[1].max(b.b[1]) {
                let dest = if b.a[1] < b.b[1] {
                    &mut after.outer
                } else {
                    &mut after.inner
                };
                if dest.replace(b).is_some() {
                    return Err("prisms require a single wall at each height".into());
                }
            }
        }
        let mut bottom = BTreeMap::new();
        let mut expose = |edge: Edge, a: Edge, b: Edge, support| -> bool {
            let l = after.solid(edge.probe(1e-6), z);
            if l == after.solid(edge.probe(-1e-6), z) {
                return false;
            }
            let (a, b) = if l { (a, b) } else { (a.rev(), b.rev()) };
            bottom.insert(a.pair(), (a, b, support));
            true
        };
        for b in [after.outer, after.inner].into_iter().flatten() {
            for w in map.angles.windows(2) {
                let arc = |z| {
                    Circle {
                        center: [0.; 2],
                        radius: at(b, z),
                    }
                    .arc(w, z)
                };
                expose(arc(z), arc(lo), arc(hi), Some(b));
            }
        }
        for &(i, side) in &map.sides {
            let edge = |z| Edge {
                a: lift(xy(side.a), z),
                b: lift(xy(side.b), z),
                ..side
            };
            if active(&tools[i]) && expose(edge(z), edge(lo), edge(hi), None) {
                // Coincident edges alone cannot establish that a tool
                // changed the material. Its interior must differ without it.
                let t = &tools[i];
                let p = edge(z).probe(1e-6);
                let add = t.role == Role::Join;
                if i >= first
                    && !live.contains(&i)
                    && after.solid(p, z) == add
                    && after.except(p, z, Some(&t.name)) != add
                {
                    live.insert(i);
                }
            }
        }
        let mut boundary = BTreeMap::new();
        for e in top.drain(..) {
            boundary.insert(e.pair(), e);
        }
        let mut next = BTreeMap::new();
        for (key, (a, b, support)) in bottom {
            if boundary.remove(&key).is_none() {
                boundary.insert(a.rev().pair(), a.rev());
            }
            let col = match previous.get(&key) {
                Some(&(id, s)) if support == s => id,
                _ => {
                    columns.push((vec![a], support.filter(|s| s.center.is_some())));
                    columns.len() - 1
                }
            };
            columns[col].0.push(b);
            next.insert(b.pair(), (col, support));
            top.push(b);
        }
        previous = next;
        caps(&before, &after, boundary.into_values().collect(), body)?;
        before = after;
    }
    caps(&before, &Slice::default(), top, body)?;
    // Retain a station along a side only when a neighbor ends there.
    let ends: BTreeSet<_> = columns
        .iter()
        .flat_map(|(c, _)| [c[0], *c.last().unwrap()])
        .flat_map(|e| [key(e.a), key(e.b)])
        .collect();
    for (c, bend) in columns {
        body.wall(&c, &ends, bend)
    }
    if let Some(i) = (first..tools.len()).find(|i| !live.contains(i)) {
        return Err(format!("{}: prism has no exposed wall", tools[i].name));
    }
    Ok(())
}
