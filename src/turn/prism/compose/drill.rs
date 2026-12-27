//! Trim a final set of cylindrical cuts against the resolved stock. Rims can
//! span adjacent planes. Shorter wall strips end on a larger bore instead.
//! Each crossing uses one common perpendicular as a sweep coordinate.
use super::*;
mod chamfer;
pub(crate) mod clip;
pub(crate) mod exit;
mod fillet;
mod sample;
pub(super) use sample::mesh;
use std::f64::consts::PI;
pub(crate) type FaceId = (usize, usize);
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct End {
    pub face: Option<FaceId>,
    pub normal: Point,
    pub z: f64,
    reach: f64,
}
// A through cut in round stock keeps the span *between* crossings.
// Two holes intersecting in planar stock keep the two outside spans.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum WallRole {
    Hole,
    Stock,
    Passage,
    // For an intersection, the larger wall survives only inside the
    // smaller cylinder. The barrel spans the two resulting end patches.
    EndWall,
    Barrel,
}
impl WallRole {
    pub fn between(self) -> bool {
        matches!(self, Self::Passage | Self::Barrel)
    }
    pub fn outside(self) -> bool {
        matches!(self, Self::Stock | Self::Barrel | Self::EndWall)
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rim {
    pub side: usize,
    pub size: f64,
    pub round: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Bore {
    pub role: WallRole,
    pub frame: Frame,
    pub r: f64,
    pub ends: [End; 2],
    pub trunk: Option<usize>,
    pub notch: Option<usize>,
    pub sectors: std::ops::Range<usize>,
    pub clip: f64,
    pub finish: Option<Rim>,
    // The stock contact of a round projects to an ellipse in the
    // transverse sampling plane. On all actual cylinders this equals r.
    minor: f64,
    pub(super) name: String,
}

impl Bore {
    fn cylinder(l: &Leaf, role: WallRole) -> Self {
        Self {
            role,
            frame: l.frame,
            r: l.radius,
            ends: l.z.map(|z| End {
                face: None,
                normal: l.frame.axes[2],
                z,
                reach: 0.,
            }),
            trunk: None,
            notch: None,
            name: l.name.clone(),
            sectors: 0..0,
            clip: 0.,
            finish: None,
            minor: l.radius,
        }
    }
    pub fn axis(&self) -> Point {
        self.frame.axes[2]
    }
    pub fn center(&self, k: usize) -> Point {
        advance(self.frame.origin, self.axis(), self.ends[k].z)
    }
    fn lateral(&self, angle: f64) -> Point {
        let (s, c) = angle.sin_cos();
        self.frame.vector([self.r * c, self.minor * s, 0.])
    }
    pub fn rim(&self, k: usize, angle: f64) -> Point {
        let d = self.lateral(angle);
        let n = self.ends[k].normal;
        advance(
            advance(self.center(k), d, 1.),
            self.axis(),
            -dot3(n, d) / dot3(n, self.axis()),
        )
    }
    // In a section normal to the common perpendicular the other bore
    // spans a pair of parallel lines. Intersect them with this generator.
    fn spans(&self, p: Point) -> bool {
        dot3(self.frame.axes[0], sub3(p, self.frame.origin)).abs() <= self.r + EPS
    }
    // Only evaluated within the shared span, including its end poles.
    fn heights(&self, other: &Self, p: Point) -> [f64; 2] {
        let [x, y, _] = local(other.frame, p);
        let gap = other.r - x.abs();
        let h = if gap < 1e-10 {
            0.
        } else {
            (gap * (other.r + x.abs())).sqrt()
        };
        let h = if other.r == other.minor {
            h
        } else {
            h * (other.minor / other.r)
        };
        let slope = dot3(self.axis(), other.frame.axes[1]);
        let mut z = [(-h - y) / slope, (h - y) / slope];
        z.sort_by(f64::total_cmp);
        z
    }
    pub fn lip(&self, other: &Self, side: usize) -> [Point; 2] {
        [0, 1].map(|k| self.joint(other, k, if side == 0 { self.clip } else { -self.clip }))
    }
    pub fn joint(&self, other: &Self, k: usize, angle: f64) -> Point {
        if let Some(rim) = self.finish.filter(|r| r.round && r.side == k) {
            return self.roll(other, rim, angle).point(0.);
        }
        let p = advance(self.frame.origin, self.lateral(angle), 1.);
        advance(
            p,
            self.axis(),
            self.trim_depth(k, self.heights(other, p)[k]),
        )
    }
    // Follow the shared saddle from the interrupted seam to the
    // opposite cylinder's seam. Cosine spacing removes both root poles.
    pub fn saddle(&self, other: &Self, half: usize, k: usize, t: f64) -> Point {
        let d = dot3(
            self.frame.axes[0],
            sub3(other.frame.origin, self.frame.origin),
        );
        let start = self.r * d.signum();
        let stop = d - other.r * d.signum();
        let x = start + (stop - start) * 0.5 * (1. - (PI * t).cos());
        let y = if t == 0. {
            0.
        } else {
            (self.r * self.r - x * x).max(0.).sqrt()
        };
        let p = self.frame.point([x, if half == 0 { y } else { -y }, 0.]);
        advance(p, self.axis(), self.heights(other, p)[k])
    }
    fn align(&mut self, n: Point) {
        self.frame.axes = [n, cross3(self.axis(), n), self.axis()]
    }
    fn fit(leaf: &Leaf, base: &Composite) -> Result<Self> {
        let (frame, r) = (leaf.frame, leaf.radius);
        let axis = frame.axes[2];
        let [lo, hi] = leaf.z;
        let mut hits = Vec::new();
        let fail = || {
            format!("{}: bore needs a complete opening inside each face, with clearance from corners and ends",leaf.name)
        };
        for (i, (f, b)) in base.patches.iter().enumerate() {
            for (j, face) in b.faces.iter().enumerate() {
                let Some(up) = face.cap else {
                    return Err("drill network needs planar stock".into());
                };
                let n = f.axes[2].map(|u| if up { u } else { -u });
                let plane = f.point(face.rings[0][0].a);
                let inside = |p| {
                    face.rings
                        .iter()
                        .filter(|ring| cap::contains(ring, xy(local(*f, p))))
                        .count()
                        % 2
                        == 1
                };
                for e in face.rings.iter().flatten() {
                    let [a, b] = [e.a, e.b].map(|v| local(frame, f.point(v)));
                    if a[2].min(b[2]) > hi + EPS || a[2].max(b[2]) < lo - EPS {
                        continue;
                    }
                    let d = sub3(b, a);
                    let t = if d[2].abs() < 1e-12 {
                        [0., 1.]
                    } else {
                        let mut t = [lo, hi].map(|z| ((z - a[2]) / d[2]).clamp(0., 1.));
                        t.sort_by(f64::total_cmp);
                        t
                    };
                    let u = xy(d);
                    let s = if dot(u, u) > 0. {
                        (-dot(xy(a), u) / dot(u, u)).clamp(t[0], t[1])
                    } else {
                        t[0]
                    };
                    if norm(xy(advance(a, d, s))) <= r + EPS {
                        return Err(fail());
                    }
                }
                let slope = dot3(axis, n);
                let normal = advance(n, axis, -slope);
                let width = magnitude(normal);
                if width > 1e-10 {
                    for z in [lo, hi] {
                        let center = advance(frame.origin, axis, z);
                        let delta = dot3(sub3(plane, center), n);
                        if delta.abs() <= width * r + EPS
                            && inside(advance(center, normal, delta / (width * width)))
                        {
                            return Err(fail());
                        }
                    }
                }
                if slope.abs() < 1e-10 {
                    continue;
                }
                let z = dot3(sub3(plane, frame.origin), n) / slope;
                if z < lo - EPS || z > hi + EPS || !inside(advance(frame.origin, axis, z)) {
                    continue;
                }
                let reach = r * width / slope.abs();
                if z - reach < lo - EPS || z + reach > hi + EPS {
                    return Err(fail());
                }
                hits.push(End {
                    face: Some((i, j)),
                    normal: n,
                    z,
                    reach,
                });
            }
        }
        hits.sort_by(|a, b| a.z.total_cmp(&b.z));
        if hits.len() == 1 {
            let entry = dot3(hits[0].normal, axis) < 0.;
            hits.insert(
                usize::from(entry),
                End {
                    face: None,
                    normal: axis,
                    z: if entry { hi } else { lo },
                    reach: 0.,
                },
            );
        }
        let [a, b]: [End; 2] = hits.try_into().map_err(|_| fail())?;
        if a.z + EPS >= b.z
            || a.face.is_some() && dot3(a.normal, axis) > 0.
            || b.face.is_some() && dot3(b.normal, axis) < 0.
        {
            return Err(fail());
        }
        Ok(Self {
            ends: [a, b],
            ..Self::cylinder(leaf, WallRole::Hole)
        })
    }
}

fn cross_pair(
    bores: &mut [Bore],
    i: usize,
    j: usize,
    used: bool,
    limits: &mut [[f64; 2]],
) -> Result<f64> {
    let (head, tail) = bores.split_at_mut(j);
    let (a, b) = (&mut head[i], &mut tail[0]);
    let bad = || {
        format!(
            "{} and {}: keep crossings clear of the ends and separate adjacent branches",
            a.name, b.name
        )
    };
    let c = cross3(a.axis(), b.axis());
    let sin = magnitude(c);
    let delta = sub3(b.frame.origin, a.frame.origin);
    if sin < 1e-10 {
        if magnitude(cross3(delta, a.axis())) > a.r + b.r + EPS {
            return Ok(0.);
        }
        return Err(bad());
    }
    let n = normalized(c);
    let offset = dot3(n, delta);
    if offset.abs() > a.r + b.r + EPS {
        return Ok(0.);
    }
    let mut away = false;
    let mut full = true;
    let mut spans = [[0.; 2]; 2];
    for ((x, y), span) in [(&*a, &*b), (&*b, &*a)].into_iter().zip(&mut spans) {
        let side = cross3(y.axis(), n);
        let t = dot3(sub3(y.frame.origin, x.frame.origin), side) / dot3(x.axis(), side);
        let spread = (y.r + x.r * dot3(x.axis(), y.axis()).abs()) / sin;
        *span = [t - spread, t + spread];
        let [l, h] = x.ends;
        away |= t + spread < l.z - l.reach - EPS || t - spread > h.z + h.reach + EPS;
        full &= t - spread > l.z + l.reach + EPS && t + spread < h.z - h.reach - EPS;
    }
    if away {
        return Ok(0.);
    }
    let d = offset.abs();
    if (d + b.r - a.r).abs() < EPS || (d - a.r - b.r).abs() < EPS {
        return Err(format!(
            "{} and {}: tangent cylinders need a positive clearance or overlap",
            a.name, b.name
        ));
    }
    let partial = d + b.r > a.r;
    if !full || a.trunk.is_some() || b.trunk.is_some() || a.notch.is_some() || (partial && used) {
        return Err(bad());
    }
    for (id, [lo, hi]) in [i, j].into_iter().zip(spans) {
        limits[id][0] = limits[id][0].min(lo);
        limits[id][1] = limits[id][1].max(hi);
    }
    let n = if offset < 0. { n.map(|x| -x) } else { n };
    a.align(n);
    b.align(n);
    b.trunk = Some(i);
    if partial {
        a.notch = Some(j);
        b.notch = Some(i)
    }
    Ok(overlap(a.r, b.r, d, sin, a.r))
}

fn overlap(large: f64, small: f64, d: f64, sin: f64, top: f64) -> f64 {
    let lo = d - small;
    let span = (top.min(d + small) - lo) / 2.;
    // Integrate the rectangular or sheared overlap in each section.
    let integral = |t: f64| {
        let x = lo + span * (1. - t.cos());
        let y = x - d;
        4. * span
            * t.sin()
            * ((small * small - y * y) * (large * large - x * x))
                .max(0.)
                .sqrt()
            / sin
    };
    let step = PI / 16.;
    (0..16)
        .map(|k| crate::turn::integrate(k as f64 * step, (k + 1) as f64 * step, integral))
        .sum()
}

// Keep the overlap of two crossing cylinders. Subsequent, disjoint
// drills inside the barrel contribute their own spans on the same wall.
pub(super) fn barrel(mut model: Composite, leaves: &[Leaf]) -> Result<Composite> {
    let (mut wall, mut barrel) = (&leaves[0], &leaves[1]);
    if wall.radius < barrel.radius {
        std::mem::swap(&mut wall, &mut barrel);
    }
    let axis = barrel.frame.axes[2];
    let center = barrel.frame.origin;
    if norm(xy(wall.frame.axes[2])) > 1e-12 || axis[2].abs() > 1e-12 && leaves.len() > 2 {
        return Err("intersect a larger upright cylinder with a smaller horizontal barrel".into());
    }
    let normal = normalized(cross3(wall.frame.axes[2], axis));
    let offset = dot3(normal, sub3(center, wall.frame.origin)).abs();
    if offset + barrel.radius >= wall.radius - EPS {
        return Err("keep the barrel radius plus lateral offset below the upright radius".into());
    }
    model.radius = wall.radius;
    model.height = [center[2] - barrel.radius, center[2] + barrel.radius];
    model.extent = wall.frame.origin[0].abs() + wall.radius;
    model.bores.push(Bore::cylinder(wall, WallRole::EndWall));
    model.bores.push(Bore::cylinder(barrel, WallRole::Barrel));
    if leaves.len() == 2 && clip::Clip::resolve(&mut model, wall, barrel, true)? {
        return Ok(model);
    }
    for drill in &leaves[2..] {
        let shift = magnitude(cross3(sub3(drill.frame.origin, center), axis));
        if magnitude(cross3(drill.frame.axes[2], axis)) > 1e-12
            || shift + drill.radius >= barrel.radius - EPS
        {
            return Err(format!(
                "{}: keep each through drill parallel to and strictly inside the barrel",
                drill.name
            ));
        }
        model.bores.push(Bore::cylinder(drill, WallRole::Passage));
    }
    // The barrel contains the drills by construction. Only the end
    // wall clips them. Check the drills against one another as usual.
    model.volume = cross_pair(&mut model.bores, 0, 1, false, &mut [[0.; 2]; 2])?;
    model.volume -= connect(&mut model.bores, |i, j| i != 1 && j != 1)?.0;
    if model.bores[1..].iter().any(|b| b.trunk != Some(0)) {
        return Err("extend the barrel and drills through both sides, clear of the ends".into());
    }
    Ok(model)
}

pub(super) fn round_stock(mut model: Composite, leaves: &[Leaf]) -> Result<Composite> {
    let stock = Bore::cylinder(&leaves[0], WallRole::Stock);
    let clear = "extend each smaller cross drill through both sides of the cylinder, clear of the ends and outer tangencies";
    let r = stock.r;
    let [a, b] = stock.ends;
    model.radius = r;
    model.volume = PI * r * r * (b.z - a.z);
    let span = |i: usize| r * stock.frame.axes[0][i].hypot(stock.frame.axes[1][i]);
    for k in 0..2 {
        let p = stock.center(k);
        model.height[0] = model.height[0].min(p[2] - span(2));
        model.height[1] = model.height[1].max(p[2] + span(2));
        model.extent = model.extent.max(p[0].abs() + span(0));
    }
    model.bores.push(stock);
    for l in &leaves[1..] {
        if l.radius >= r - EPS {
            return Err(clear.into());
        }
        model.bores.push(Bore::cylinder(l, WallRole::Passage));
    }
    if leaves.len() == 2 && clip::Clip::resolve(&mut model, &leaves[0], &leaves[1], false)? {
        return Ok(model);
    }
    model.volume -= connect(&mut model.bores, |_, _| true)?.0;
    if model.bores[1..]
        .iter()
        .any(|b| b.trunk != Some(0) || b.notch.is_some())
    {
        return Err(clear.into());
    }
    Ok(model)
}

pub(super) fn resolve(steps: &Steps, g: &Program, reason: String) -> Result<Composite> {
    let cut = steps
        .iter()
        .rposition(|(op, s)| {
            *op != Boolean::Subtract || !matches!(s.profile, Profile::Cylinder { .. })
        })
        .unwrap_or(0)
        + 1;
    let count = steps.len() - cut;
    if count == 0
        || g.leaves[..g.leaves.len() - count]
            .iter()
            .any(|l| l.radius > 0.)
    {
        return Err(reason);
    }
    let mut model = Composite::resolve(&steps[..cut])?;
    model.plan = steps.to_vec();
    let (stock, leaves) = g.leaves.split_at(g.leaves.len() - count);
    let mut bores = match leaves
        .iter()
        .map(|l| Bore::fit(l, &model))
        .collect::<Result<Vec<_>>>()
    {
        Ok(v) => v,
        Err(e) => return exit::resolve(model, stock, leaves, e),
    };
    bores.sort_by(|a, b| b.r.total_cmp(&a.r));
    for b in &bores {
        model.volume -= PI * b.r * b.r * (b.ends[1].z - b.ends[0].z);
        model.radius = model.radius.max(b.r);
    }
    model.volume += connect(&mut bores, |_, _| true)?.0;
    model.bores = bores;
    Ok(model)
}

// The overlap envelope on each axis is also the forbidden interval for
// exterior faces. Keep it separate from the axial limits of the tool.
fn connect(
    bores: &mut [Bore],
    candidate: impl Fn(usize, usize) -> bool,
) -> Result<(f64, Vec<[f64; 2]>)> {
    let mut limits = vec![[f64::INFINITY, f64::NEG_INFINITY]; bores.len()];
    let mut overlap = 0.;
    for i in 0..bores.len() {
        for j in i + 1..bores.len() {
            if !candidate(i, j) {
                continue;
            }
            let n = bores[i].frame.axes[0];
            let locked = bores.iter().any(|b| b.trunk == Some(i));
            overlap += cross_pair(bores, i, j, locked, &mut limits)?;
            if locked && bores[j].trunk == Some(i) {
                if dot3(n, bores[j].axis()).abs() > 1e-10 {
                    return Err("branches on one bore must share a transverse direction".into());
                }
                bores[i].align(n);
                bores[j].align(n);
            }
        }
    }
    Ok((overlap, limits))
}
