//! Cut or extend one radial sector, then rotate copies of its boundary.
//! Intersections are solved on the nominal meridian, never on triangles.
use super::*;
use crate::design::Point;
use std::f64::consts::FRAC_PI_2;

const CLEAR: f64 = 0.001;
pub const MAX_ARMS: u8 = 24;
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Cut {
    pub diameter: Length,
    pub z: Length,
    pub offset: Length,
    pub tilt: i16,
}
pub const MAX_CUTS: usize = 16;
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Relief {
    pub start: Length,
    pub end: Length,
    /// Signed radial depth. Positive adds material, negative removes it.
    pub depth: Length,
    pub ramp: Length,
    /// Full included angle in degrees.
    pub span: i16,
}

/// A radial boss with a flat end perpendicular to its axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Boss {
    pub diameter: Length,
    /// Height on the central rotation axis before tilting about local Y.
    pub z: Length,
    /// Radial projection of the end center, measured from the rotation axis.
    pub end: Length,
    /// Setback of the tangent root in the branch section. Zero keeps a sharp shoulder.
    pub blend: Length,
    /// Signed degrees about local Y. A negative pitch raises the free end.
    pub tilt: i16,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pattern {
    pub count: u8,
    pub degrees: i16,
    /// Diameter and center height. Overlapping drills can share one outlet.
    pub cuts: Vec<Cut>,
    pub slot: Option<[Length; 2]>,
    pub relief: Option<Relief>,
    pub join: Option<Boss>,
}
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Network {
    pub pattern: Pattern,
    pub patches: Vec<Patch>,
    split: Option<usize>,
    pub beta: f64,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Tool {
    pub r: f64,
    pub z: f64,
    pub slope: f64,
}
impl Tool {
    pub fn section(self, t: f64) -> Rz {
        [self.r * t.cos().max(0.), self.z + self.r * t.sin()]
    }
    fn phase(self, z: f64) -> f64 {
        ((z - self.z) / self.r).clamp(-1., 1.).asin()
    }
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Span {
    pub tool: Tool,
    pub a: f64,
    pub b: f64,
}
impl Span {
    pub(super) fn at(self, v: f64) -> Rz {
        self.tool.section(self.a + (self.b - self.a) * v)
    }
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Start {
    Wall(f64),
    Plane(f64),
    Trim(Span, f64, f64),
}
/// All sheets share the same boundary evaluation for CAD and meshes.
/// u crosses the sheet and v follows a profile or a cutter section.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Patch {
    Slice(sections::Strip),
    Border(Band, f64, [f64; 2]),
    Skin(Band, Option<Span>),
    // Sweep a meridian between two angles, or connect two meridians in one plane.
    Sweep(Band, [f64; 2]),
    Web(Band, Band, f64),
    // A cylindrical wall in coordinates aligned to a through drill.
    Window(Band, Crossing, i8),
    Tunnel(Crossing, [Band; 2]),
    Base(Band, f64),
    // End slots divide an incident wall arc at the floor. Both outputs
    // retain that vertex, including on the unslotted side of the seam.
    Split(Band, f64, Option<Span>),
    Rim(Band, f64),
    Floor(Band, f64, f64),
    Side {
        y: f64,
        walls: [Band; 2],
        z: [f64; 2],
    },
    Blend(Span, Band, f64, f64),
    Bridge(bridge::Bridge),
    Clipped(breakout::Breakout),
    Channel(breakout::Breakout),
    Flank(breakout::Breakout, bool),
    Wrap(bridge::Bridge),
    Barrel {
        start: Start,
        span: Span,
        inner: Option<Band>,
        outer: Band,
        end: Option<f64>,
        add: bool,
        breaks: [Option<f64>; 2],
    },
    Lid {
        end: f64,
        span: Span,
        bore: Span,
    },
}
mod blend;
mod branch;
mod breakout;
type Opening = (Band, f64, f64, Option<Patch>);
mod bridge;
mod crossing;
mod pass;
mod relief;
mod sections;
pub(crate) use crossing::Crossing;
pub(crate) use sections::Rail;
fn axial(r: f64, y: f64) -> f64 {
    let y = y.abs();
    if r - y <= 1e-12 {
        0.
    } else {
        ((r - y) * (r + y)).sqrt()
    }
}
impl Band {
    pub(crate) fn conical(self) -> bool {
        self.a[0] != self.b[0] && self.a[1] != self.b[1]
    }
    pub(super) fn radius(self, z: f64) -> f64 {
        self.a[0] + (self.b[0] - self.a[0]) * ((z - self.a[1]) / (self.b[1] - self.a[1]))
    }
    fn between(self, z0: f64, z1: f64) -> Self {
        let a = [self.radius(z0), z0];
        let b = [self.radius(z1), z1];
        if self.a[1] < self.b[1] {
            Self { a, b, center: None }
        } else {
            Self {
                a: b,
                b: a,
                center: None,
            }
        }
    }
}
use Patch::*;
impl Patch {
    pub fn split(self, edge: usize) -> bool {
        matches!(self,Split(b,..) if edge==if b.a[1]<b.b[1]{2}else{0})
    }
    // One generator may border both the next barrel and a flat ledge.
    pub fn knot(self, edge: usize) -> Option<f64> {
        if let Barrel { breaks, .. } | Slice(sections::Strip { breaks, .. }) = self {
            match edge {
                0 => breaks[0],
                2 => breaks[1].map(|t| 1. - t),
                _ => None,
            }
        } else {
            None
        }
    }
    pub fn point(self, beta: f64, u: f64, v: f64) -> Point {
        let ray = |r: f64, z: f64, y: f64| {
            let a = if y == 0. {
                0.
            } else {
                y.atan2(axial(r, y)).min(beta)
            };
            let (s, c) = (a + (beta - a) * u).sin_cos();
            [r * c, r * s, z]
        };
        match self {
            Sweep(..) | Web(..) => self.swept(beta, u, v, |a| a),
            Slice(q) => q.at(v, u),
            Border(b, y, _) => if b.a[1] == b.b[1] {
                Base(b, y)
            } else {
                Rim(b, y)
            }
            .point(beta, u, v),
            Window(b, c, zone) => c.wall(b, zone, u, v),
            Tunnel(c, radii) => c.tunnel(radii, u, v),
            Skin(b, None) => {
                let [r, z] = b.at(v);
                ray(r, z, 0.)
            }
            Skin(b, Some(g)) => {
                let [y, z] = g.on(b, if b.a[1] < b.b[1] { v } else { 1. - v });
                ray(b.radius(z), z, y)
            }
            Rim(b, y) => {
                let [r, z] = b.at(v);
                ray(r, z, y)
            }
            Split(b, y, span) => {
                let top = if b.a[1] < b.b[1] { v } else { 1. - v };
                let [w, z] = span.map_or([0., b.at(v)[1]], |g| g.at(top));
                let r = b.radius(z);
                let start = (w / r).asin();
                let a = ((y / r).asin() - start) / (beta - start);
                let t = if u <= 0.5 {
                    2. * u * a
                } else {
                    a + (2. * u - 1.) * (1. - a)
                };
                let angle = start + (beta - start) * (u * (1. - top) + t * top);
                [r * angle.cos(), r * angle.sin(), z]
            }
            Side { y, walls, z } => {
                let h = z[0] + (z[1] - z[0]) * v;
                let [a, b] = walls.map(|w| axial(w.radius(h), y));
                [a + (b - a) * u, y, h]
            }
            Floor(b, from, y) => {
                let [r, z] = b.at(v);
                let a = (from / r).asin();
                let (s, c) = (a + u * ((y / r).asin() - a)).sin_cos();
                [r * c, r * s, z]
            }
            Base(b, y) => {
                let x = |r| axial(r, y).max(y / beta.min(FRAC_PI_2).tan());
                let r = (x(b.a[0]) * (1. - v) + x(b.b[0]) * v).hypot(y);
                ray(r, b.a[1], y)
            }
            Wrap(sheet) => {
                let [y, z] = sheet.at(v);
                ray(sheet.wall.radius(z), z, y)
            }
            Bridge(sheet) => sheet.point(u, v),
            Clipped(n) => n.point(u, v),
            Channel(n) => {
                let a = n.inside(v);
                let b = n.point(1., v);
                [a[0] + u * (b[0] - a[0]), a[1], a[2]]
            }
            Flank(n, inside) => {
                let (b, [_, y, z]) = if inside {
                    (n.core, n.inside(1. - v))
                } else {
                    (n.wall, n.point(0., v))
                };
                ray(b.radius(z), z, y)
            }
            Blend(t, b, d, stop) => t.blend(b, d, u * stop, v),
            Barrel {
                start,
                span,
                inner,
                outer,
                end,
                add,
                ..
            } => {
                let setback = match start {
                    Start::Plane(x) => {
                        let [y, z] = span.at(v);
                        return [x + u * (end.unwrap() - x), y, z];
                    }
                    Start::Wall(d) => d,
                    Start::Trim(..) => 0.,
                };
                if span.tool.slope != 0. || setback > 0. {
                    let start =
                        span.toe(if add { outer } else { inner.unwrap_or(outer) }, setback, v);
                    let finish =
                        end.map_or_else(|| span.root(outer, v), |e| span.lip(e, span.tool.r, v));
                    return std::array::from_fn(|j| start[j] * (1. - u) + finish[j] * u);
                }
                let [y, z] = span.at(v);
                let wall = axial(outer.radius(z), y);
                let low = if add {
                    wall
                } else {
                    inner
                        .map_or(0., |b| axial(b.radius(z), y))
                        .max(y / beta.min(FRAC_PI_2).tan())
                };
                let high = match start {
                    Start::Trim(t, d, stop) => t.blend(outer, d, stop, v)[0],
                    _ => end.unwrap_or(wall),
                };
                [low * (1. - u) + high * u, y, z]
            }
            Lid { end, span, bore } => {
                if span.tool.z == bore.tool.z {
                    span.lip(end, bore.tool.r + (span.tool.r - bore.tool.r) * u, v)
                } else {
                    let a = bore.lip(end, bore.tool.r, v);
                    let b = span.lip(end, span.tool.r, v);
                    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * u)
                }
            }
        }
    }
    pub fn reversed(self) -> bool {
        matches!(
            self,
            Barrel { add: true, .. } | Blend(..) | Bridge(_) | Clipped(_) | Slice(_)
        )
    }
}
/// An orthogonal map from one half of the reference sector to world-local axes.
#[derive(Clone, Copy)]
pub(crate) struct Sector {
    phase: f64,
    c: f64,
    s: f64,
    pub reflected: bool,
    flip: bool,
    mirror: bool,
}
impl Sector {
    pub fn local(self, p: Patch, beta: f64) -> Option<Patch> {
        let orient = |mut c: Crossing| {
            if self.flip {
                c.slope = -c.slope;
            }
            if self.flip ^ self.reflected ^ self.mirror {
                c.offset = -c.offset;
            }
            c
        };
        Some(match p {
            // Merge neighboring portions of the same surface before
            // either writer samples them, including across the sector seam.
            Sweep(..) if self.reflected => return None,
            Sweep(b, [0., a]) => Sweep(b, [-a, a]),
            Sweep(b, [a, _]) => Sweep(b, [a, 2. * beta - a]),
            Window(b, c, z) => Window(b, orient(c), z),
            Tunnel(c, r) => Tunnel(orient(c), r),
            _ => p,
        })
    }
    pub fn map(self, [x, y, z]: Point) -> Point {
        let y = if self.reflected { -y } else { y };
        [self.c * x - self.s * y, self.s * x + self.c * y, z]
    }
}
impl Network {
    pub(crate) fn conical_slot(&self) -> bool {
        self.patches
            .iter()
            .any(|p| matches!(p, Rim(b, _) if b.conical()))
    }
    pub fn faces<'a, T>(&self, s: Sector, all: &'a [T]) -> &'a [T] {
        match self.split {
            None => all,
            Some(i) if s.flip => &all[i..],
            Some(i) => &all[..i],
        }
    }
    pub fn sectors(&self, mirror: bool) -> impl Iterator<Item = Sector> + '_ {
        let start = f64::from(self.pattern.degrees).to_radians();
        (0..self.pattern.count).flat_map(move |i| {
            let angle = start + 2. * self.beta * f64::from(i);
            let phase = if mirror { -angle } else { angle };
            let (s, c) = phase.sin_cos();
            [false, true].map(move |reflected| Sector {
                phase,
                c,
                s,
                reflected,
                flip: i == 1,
                mirror,
            })
        })
    }
}
/// Half a transverse cylinder between the two supports it crosses.
struct Pass {
    outer: Band,
    inner: Option<Band>,
    span: Span,
    add: bool,
    end: Option<f64>,
}
// Across the height of a straight drill its squared half-width is
// r² - (h-z)². Comparing two drills cancels h², leaving one crossing.
// Only the widest cut owns the boundary and subtracts volume.
fn envelope(t: Tool, drills: &[Tool], slot: Option<(f64, f64)>) -> Result<Vec<[f64; 2]>> {
    let mut visible = vec![];
    let (mut lo, mut hi) = (t.z - t.r, t.z + t.r);
    for q in drills {
        let d = q.z - t.z;
        if *q == t || d.abs() > t.r + q.r {
            continue;
        }
        let switch = t.z + (d * d + t.r * t.r - q.r * q.r) / (2. * d);
        if d > 0. {
            hi = hi.min(switch)
        } else {
            lo = lo.max(switch)
        }
    }
    let mut keep = |a, b| {
        if b > a {
            visible.push([a, b])
        }
    };
    if let Some((z, y)) = slot.filter(|(z, _)| hi > *z) {
        let reach = axial(t.r, y);
        let start = t.z - reach;
        let end = t.z + reach;
        if start > z || end < z {
            keep(lo, hi.min(z));
            lo = lo.max(start).max(z);
        }
        hi = hi.min(end)
    }
    keep(lo, hi);
    if visible.is_empty() {
        return Err("a drill is completely covered by other cuts".into());
    }
    Ok(visible)
}
// The exposed slot walls are the gaps between visible drill arcs.
fn slot_runs(drills: &[Tool], z: f64, y: f64, top: f64) -> Result<(f64, Vec<[f64; 2]>)> {
    let mut floor = 0_f64;
    let mut gaps = vec![];
    for t in drills {
        if t.z + t.r < z - CLEAR {
            continue;
        }
        let reach = axial(t.r, y);
        let h = (t.z - z).abs();
        if (z - t.z - t.r).abs() < CLEAR
            || (h.hypot(y) - t.r).abs() < CLEAR
            || t.z + t.r >= top - CLEAR
            || (t.r - y).abs() < CLEAR && t.z >= z
        {
            return Err("slot grazes a drill or the upper rim".into());
        }
        floor = floor.max(axial(t.r, h));
        if reach > 0. && t.z + reach > z {
            gaps.push([t.z - reach, t.z + reach])
        }
    }
    gaps.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut start = z;
    let mut runs = vec![];
    for [lo, hi] in gaps {
        if lo > start {
            runs.push([start, lo])
        }
        start = start.max(hi)
    }
    runs.push([start, top]);
    Ok((floor, runs))
}

impl Pattern {
    pub(super) fn resolve(self, bands: &[Band], volume: &mut f64) -> Result<Network> {
        if !(1..=MAX_ARMS).contains(&self.count) {
            return Err(format!("radial count must be 1 to {MAX_ARMS}"));
        }
        crate::design::checked_degrees(self.degrees)?;
        if self.relief.is_some() {
            return self.relieve(bands, volume);
        }
        let original = *volume;
        if self.count == 2
            && self.slot.is_none()
            && self.join.is_none()
            && (1..=2).contains(&self.cuts.len())
            && self.cuts.iter().all(|c| {
                c.offset.mm() == 0.
                    && (1..90).contains(&c.tilt.unsigned_abs())
                    && c.diameter == self.cuts[0].diameter
            })
            && (self.cuts.len() == 1 || self.cuts[0].tilt != self.cuts[1].tilt)
        {
            if let Ok(net) = self.clone().separate(bands, volume) {
                return Ok(net);
            }
            *volume = original;
            return self.sections(bands, volume);
        }
        self.separate(bands, volume)
    }
    fn separate(self, bands: &[Band], volume: &mut f64) -> Result<Network> {
        // A tool starts at the axis. Even a full-circle sector only cuts
        // its forward half. Keep the entire sector for the surrounding wall.
        let half_sector = PI / f64::from(self.count);
        let beta = half_sector.min(FRAC_PI_2);
        let mut patches = vec![];
        if self.cuts.len() > MAX_CUTS {
            return Err(format!("at most {MAX_CUTS} cut rows"));
        }
        let mut passes = vec![];
        let mut openings = vec![];
        let top = bands.iter().map(|b| b.a[1]).fold(0., f64::max);
        let slot = self
            .slot
            .map(|[w, d]| -> Result<_> {
                Ok((
                    top - d.positive("slot depth")?.mm(),
                    w.positive("slot width")?.mm() / 2.,
                ))
            })
            .transpose()?;
        let branch::Junction {
            tube: mut boss,
            setback,
            shoulder,
        } = self.junction(bands, beta, &mut passes)?;
        let mut ranges: Vec<(f64, f64, bool)> = vec![];
        let mut drills = vec![];
        for c in &self.cuts {
            let t = Tool {
                r: c.diameter.positive("drill diameter")?.mm() / 2.,
                z: c.z.mm(),
                slope: boss.map_or(0., |(b, ..)| b.slope),
            };
            if let Some((b, e)) = boss.filter(|(b, ..)| b.slope != 0.) {
                if t.r + CLEAR >= b.r {
                    return Err("bore must leave a clear wall".into());
                }
                passes.extend(t.inclined(bands, false, Some(e), beta)?);
                continue;
            }
            let skew = c.offset.mm() != 0. || c.tilt != 0;
            let mut reach = t.r;
            if skew {
                if self.count == 1
                    && boss.is_none()
                    && self.cuts.len() == 1
                    && self.slot.is_none()
                    && c.offset.mm() == 0.
                    && c.tilt.unsigned_abs() < 90
                {
                    let axis = Tool {
                        slope: -f64::from(c.tilt).to_radians().tan(),
                        ..t
                    };
                    passes.extend(axis.through(bands, beta)?);
                    continue;
                }
                if self.count != 2 {
                    return Err("offset and tilt require two opposing axes".into());
                }
                reach = Crossing::apply(bands, *c, t, volume, &mut patches, &mut openings)?;
            }
            for &(z, r, oblique) in &ranges {
                let d = (z - t.z).abs();
                if d <= reach + r + CLEAR
                    && (skew || oblique || d > reach + r - CLEAR || d <= (r - reach).abs() + CLEAR)
                {
                    return Err("drills must cross cleanly or have clearance".into());
                }
            }
            ranges.push((t.z, reach, skew));

            if let Some((b, _)) = boss {
                let dz = (t.z - b.z).abs();
                if !skew
                    && self.cuts.len() == 1
                    && dz > 0.
                    && dz + reach >= b.r
                    && dz <= reach + b.r + setback + CLEAR
                    && setback > 0.
                    && !passes.is_empty()
                {
                    *volume += 2.
                        * f64::from(self.count)
                        * breakout::Breakout::resolve(
                            bands,
                            &passes,
                            t,
                            (setback, shoulder),
                            beta,
                            &mut patches,
                            &mut openings,
                        )?;
                    passes.clear();
                    boss = None;
                    continue;
                }
                if dz <= reach + b.r + setback + CLEAR
                    && (skew || dz + reach + CLEAR >= b.r || dz + CLEAR >= reach)
                {
                    return Err("cut must clear the full shoulder or stay inside the lip and cover the branch axis".into());
                }
            }
            if skew && slot.is_some_and(|(z, _)| z <= t.z + reach + CLEAR) {
                return Err("slot must clear oblique drill".into());
            }
            if !skew {
                drills.push(t);
            }
        }
        if let Some((tool, ..)) = boss {
            if slot.is_some_and(|(z, _)| tool.z + tool.r + CLEAR >= z) {
                return Err("slot must clear the boss".into());
            }
        }
        if self.cuts.is_empty() && boss.is_none() && slot.is_none() {
            return Err("radial requires a cut, slot or join".into());
        }
        for &t in &drills {
            let end = boss
                .filter(|(b, ..)| (t.z - b.z).abs() < b.r)
                .map(|(_, e)| e);
            for range in envelope(t, &drills, slot)? {
                passes.extend(Pass::split(bands, t, false, end, beta, range)?);
            }
        }
        // Partition the lip and both cylinders by the polar angles of
        // every wall seam and every intersection of exposed drill arcs.
        let mut rims = Vec::new();
        if let Some((tool, end)) = boss {
            rims = tool.rims(&passes, beta)?;
            for &(span, bore) in &rims {
                patches.push(Lid { end, span, bore });
            }
        }
        let mut windows = vec![];
        for p in &passes {
            if self.count == 1
                && p.span.tool.slope == 0.
                && !p.add
                && p.inner.is_none_or(|b| {
                    let r = |u| b.radius(p.span.at(u)[1]);
                    r(0.).min(r(1.)) <= p.span.tool.r + CLEAR
                })
            {
                return Err(
                    "a single radial cut needs a clear inner bore wider than the drill".into(),
                );
            }
            let spans = if p.end.is_some() {
                rims.iter()
                    .filter_map(|&(outer, inner)| {
                        let s = if p.add { outer } else { inner };
                        (s.tool == p.span.tool
                            && s.a >= p.span.a - 1e-10
                            && s.b <= p.span.b + 1e-10)
                            .then_some(s)
                    })
                    .collect()
            } else {
                p.intervals(beta)?
            };
            for span in spans {
                let breaks = [0., 1.].map(|v| {
                    // Only an exposed step can add a knot to a generator.
                    if p.end.is_some() || span.tool.slope != 0. {
                        return None;
                    }
                    let [y, z] = span.at(v);
                    let hi = axial(p.outer.radius(z), y);
                    let lo = p
                        .inner
                        .map_or(0., |b| axial(b.radius(z), y))
                        .max(y / beta.tan());
                    passes.iter().find_map(|q| {
                        if q.span.tool != span.tool
                            || q.outer == p.outer
                            || (q.span.at(0.)[1] - z)
                                .abs()
                                .min((q.span.at(1.)[1] - z).abs())
                                > 1e-8
                        {
                            return None;
                        }
                        let x = axial(q.outer.radius(z), y);
                        (x < hi - 1e-8).then_some((x - lo) / (hi - lo))
                    })
                });
                let [y, z] = span.at(0.5);
                let d = if p.add { setback } else { 0. };
                let copies = 2. * f64::from(self.count);
                let start = if let branch::Shoulder::Trim(tool, stop) = shoulder {
                    let arc = Span { tool, ..span };
                    *volume += copies * (p.volume(span, beta) + arc.extra(p.outer, setback, stop));
                    patches.push(Blend(arc, p.outer, setback, stop));
                    windows.push((p.outer, arc.expanded(setback), true));
                    Start::Trim(arc, setback, stop)
                } else if let (true, branch::Shoulder::Across(toe)) = (p.add, shoulder) {
                    let sheet = bridge::Bridge {
                        span,
                        band: p.span,
                        wall: p.outer,
                        width: d,
                        toe,
                    };
                    *volume +=
                        copies * (p.volume(span.expanded(d), beta) - sheet.removed(p.end.unwrap()));
                    openings.push((p.outer, sheet.at(0.)[1], sheet.at(1.)[1], Some(Wrap(sheet))));
                    patches.push(Bridge(sheet));
                    Start::Plane(toe)
                } else {
                    *volume += copies * p.volume(span, beta);
                    if d > 0. {
                        *volume += copies * span.extra(p.outer, d, 1.);
                        patches.push(Blend(span, p.outer, d, 1.));
                    }
                    Start::Wall(d)
                };
                patches.push(Barrel {
                    start,
                    span,
                    inner: p.inner,
                    outer: p.outer,
                    end: p.end,
                    add: p.add,
                    breaks,
                });
                if matches!(start, Start::Wall(_)) && (p.end.is_none() || p.add) {
                    windows.push((p.outer, span.expanded(d), true))
                }
                if let Some(i) = p.inner.filter(|_| !p.add) {
                    windows.push((
                        i,
                        span,
                        span.tool.slope != 0. || y < i.radius(z) * beta.sin(),
                    ))
                }
            }
        }

        let mut runs = vec![];
        if let Some((z, y)) = slot {
            if z < CLEAR {
                return Err("slot must clear the base".into());
            }
            let upper = bands
                .iter()
                .filter(|b| b.a[1].max(b.b[1]) >= z - CLEAR)
                .collect::<Vec<_>>();
            let rim = "slot needs one annular rim with a floor above its shoulder";
            let cap = **upper
                .iter()
                .find(|b| b.a[1] == top && b.b[1] == top)
                .ok_or(rim)?;
            if upper.len() != 3
                || upper.iter().any(|b| {
                    b.center.is_some()
                        || **b != cap
                            && (b.a[1].min(b.b[1]) >= z - CLEAR || b.a[1].max(b.b[1]) != top)
                })
            {
                return Err(rim.into());
            }
            let inner = **upper.iter().find(|b| b.a == cap.b).ok_or(rim)?;
            let outer = **upper.iter().find(|b| b.b == cap.a).ok_or(rim)?;
            let [ri, ro] = [inner, outer].map(|b| b.radius(z));
            if ri.min(cap.b[0]) * beta.sin() <= y + CLEAR {
                return Err("slots overlap at inner rim or rim has no bore".into());
            }
            let (floor, exposed) = slot_runs(&drills, z, y, top)?;
            runs = exposed;
            if floor < y {
                patches.push(Floor(
                    Band {
                        a: [ro, z],
                        b: [ri, z],
                        center: None,
                    },
                    floor,
                    y,
                ));
            }
            let slice = |r: f64| r * r * (y / r).asin() + y * axial(r, y);
            for &[a, b] in &runs {
                patches.push(Side {
                    y,
                    walls: [inner, outer],
                    z: [a, b],
                });
                *volume -= f64::from(self.count)
                    * if [inner, outer].iter().all(|w| w.a[0] == w.b[0]) {
                        (b - a) * (slice(ro) - slice(ri))
                    } else {
                        integrate(a, b, |h| slice(outer.radius(h)) - slice(inner.radius(h)))
                    };
            }
        }
        for &(b, s, visible) in &windows {
            openings.push((
                b,
                s.on(b, 0.)[1],
                s.on(b, 1.)[1],
                visible.then(|| match slot {
                    Some((z, y)) if (s.at(1.)[1] - z).abs() < 1e-8 && s.at(1.)[0] < y - CLEAR => {
                        Split(b, y, Some(s))
                    }
                    _ => Skin(b, Some(s)),
                }),
            ));
        }
        openings.sort_by(|a, b| a.1.total_cmp(&b.1));
        for &b in bands {
            if let Some((_, y)) = slot.filter(|(z, ..)| b.a[1].max(b.b[1]) > *z) {
                if b.a[1] == b.b[1] {
                    patches.push(Base(b, y));
                    continue;
                }
                for &[lo, hi] in &runs {
                    patches.push(Rim(b.between(lo, hi), y));
                }
            }
            if b.a[1] == b.b[1] {
                let z = b.a[1];
                let width = windows
                    .iter()
                    .flat_map(|(b, s, _)| [s.on(*b, 0.), s.on(*b, 1.)])
                    .find(|&[y, h]| y > CLEAR * 0.01 && (h - z).abs() < 1e-8)
                    .map(|p| p[0]);
                patches.push(width.map_or(Skin(b, None), |y| Base(b, y)));
                continue;
            }
            let mut low = b.a[1].min(b.b[1]);
            let high = b.a[1].max(b.b[1]);
            let plain = |a: f64, h: f64| {
                if let Some((z, y)) = slot.filter(|(z, _)| h >= *z) {
                    return (a < z - 1e-8).then(|| Split(b.between(a, z), y, None));
                }
                (a < h - 1e-8).then(|| Skin(b.between(a, h), None))
            };
            for &(_, z, end, patch) in openings.iter().filter(|(q, ..)| *q == b) {
                patches.extend(plain(low, z));
                patches.extend(patch);
                low = end;
            }
            if slot.is_some_and(|(z, _)| high > z) {
                patches.extend(plain(low, high))
            } else if low < high - 1e-8 {
                patches.push(Skin(
                    if low == b.a[1].min(b.b[1]) {
                        b
                    } else {
                        b.between(low, high)
                    },
                    None,
                ))
            }
        }
        Ok(Network {
            pattern: self,
            beta: half_sector,
            split: None,
            patches,
        })
    }
}
pub(super) const KEY_SCALE: f64 = 1e8;
pub(crate) fn key(p: Point) -> [i64; 3] {
    p.map(|v| (v * KEY_SCALE).round() as i64)
}
