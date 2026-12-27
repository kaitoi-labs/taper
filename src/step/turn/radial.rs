//! Adjacent sheets refer to one oriented STEP edge. Fit only non-circular
//! trim curves. The cylinders, cones, planes and tori stay analytic.
use super::*;
use crate::turn::radial::{key, Network, Patch, Patch::*, Rail, Sector};
use std::collections::BTreeMap;
type Node = [i64; 3];
#[derive(Default)]
pub(super) struct Graph {
    vertices: BTreeMap<Node, Id>,
    edges: BTreeMap<(Id, Id, Node), Id>,
}
pub(super) enum Trace<'a> {
    Fitted(&'a [Id]),
    Line,
    Arc(Point),
    Trim(Point),
    Ellipse(Point, Point, f64, f64),
    Smooth,
}
impl Graph {
    pub(super) fn edge(
        &mut self,
        w: &mut Writer,
        at: impl Fn(f64) -> Point,
        trace: Trace<'_>,
    ) -> Result<Option<Id>> {
        let [a, b] = [at(0.), at(1.)];
        let [i, j] = [a, b].map(|p| *self.vertices.entry(key(p)).or_insert_with(|| w.vertex(p)));
        if i == j {
            return Ok(None);
        }
        let mid = at(0.5);
        let pair = (
            i.min(j),
            i.max(j),
            if matches!(trace, Trace::Line) {
                [0; 3]
            } else {
                key(mid)
            },
        );
        let sign = if i < j { 1 } else { -1 };
        if let Some(e) = self.edges.get(&pair) {
            return Ok(Some(sign * e));
        }
        let e = match trace {
            Trace::Line => {
                let curve = w.line(a, unit(sub(b, a)));
                w.edge(i, j, curve)
            }
            Trace::Arc(o) => {
                let v = sub(a, o);
                let axis = w.axis(o, unit(cross(sub(mid, a), sub(b, a))), unit(v));
                let curve = w.entity(format!("CIRCLE('',#{axis},{})", real(dot(v, v).sqrt())));
                w.edge(i, j, curve)
            }
            Trace::Ellipse(o, major, r, s) => {
                let axis = w.axis(o, unit(cross(sub(mid, a), sub(b, a))), major);
                let curve = w.entity(format!("ELLIPSE('',#{axis},{},{})", real(r), real(s)));
                w.edge(i, j, curve)
            }
            Trace::Fitted(ids) => w.spline_ids(i, j, ids, fit::DEG),
            Trace::Smooth => {
                let [poles] = controls::<1>(|_, t| at(t))?;
                w.spline(i, j, poles)
            }
            Trace::Trim(axis) => {
                // When a tool breaks through a smaller bore the axial
                // coordinate can have a square-root endpoint. Fit in the
                // square root of the parameter distance at that end.
                let pole = |p| dot(p, axis).abs() < 1e-7;
                let [poles] = controls::<1>(|_, t| {
                    at(match (pole(a), pole(b)) {
                        (true, false) => t * t,
                        (false, true) => t * (2. - t),
                        _ => t,
                    })
                })?;
                w.spline(i, j, poles)
            }
        };
        self.edges.insert(pair, sign * e);
        Ok(Some(e))
    }
}
/// A full band is two half-circles. Split their shared latitudes where
/// neighboring sectors end. An optional offset alternates about each axis.
fn latitude(n: &Network, p: Patch, k: usize, sector: usize, mirror: bool) -> (u8, Option<f64>) {
    let count = n.pattern.count;
    if p.split(k) {
        return (2, None);
    }
    if k.is_multiple_of(2) {
        let end = |b: crate::turn::Band| if k == 0 { b.a } else { b.b };
        match p {
            Skin(b, None)
                if end(b)[0] > 0.
                    && !n.patches.iter().any(
                        |other| matches!(other,Skin(c,None) if *c!=b && (c.a==end(b)||c.b==end(b))),
                    ) =>
            {
                // Walk the upper boundary in the opposite direction.
                let offset = n.half_span().map(|a| {
                    if k == 2 && count % 2 == 1 {
                        1. - a / n.beta
                    } else {
                        a / n.beta
                    }
                });
                return (count, offset);
            }
            Sweep(b, [lo, _]) => {
                // The seat spans the gap to the next axis. Mirroring reverses their order.
                let middle = if lo <= 0. {
                    sector
                } else if mirror {
                    sector.abs_diff(1)
                } else {
                    sector + 1
                };
                if (middle == 0 || middle == usize::from(count))
                    && n.patches
                        .iter()
                        .any(|p| matches!(p,Skin(c,None) if c.a==end(b)||c.b==end(b)))
                {
                    return (2, None);
                }
            }
            _ => {}
        }
    }
    (1, None)
}

impl Writer {
    fn drill(&mut self, s: Sector, y: f64, z: f64, m: f64, r: f64) -> (Id, bool) {
        let axis = self.axis(
            s.map([0., y, z]),
            unit(s.map([1., 0., m])),
            s.map([0., 1., 0.]),
        );
        (
            self.entity(format!("CYLINDRICAL_SURFACE('',#{axis},{})", real(r))),
            false,
        )
    }
    fn sheet(&mut self, p: Patch, s: Sector) -> (Id, bool) {
        match p {
            Flank(n, i) => self.support(if i { n.core } else { n.wall }),
            Channel(n) => self.drill(s, 0., n.bore.tool.z, 0., n.bore.tool.r),
            Blend(..) | Clipped(_) | Bridge(_) => unreachable!("fitted before analytic supports"),
            Wrap(sheet) => self.support(sheet.wall),
            Web(raised, host, angle) => {
                let (y, x) = angle.sin_cos();
                (
                    self.plane([0.; 3], s.map([-y, x, 0.]), Z),
                    raised.at(0.5)[0] > host.at(0.5)[0],
                )
            }
            Sweep(b, _) | Border(b, ..) | Skin(b, _) | Base(b, _) | Floor(b, ..)
                if b.a[1] == b.b[1] =>
            {
                (self.plane([0., 0., b.a[1]], Z, X), b.a[0] > b.b[0])
            }
            Sweep(b, _)
            | Border(b, ..)
            | Skin(b, _)
            | Base(b, _)
            | Floor(b, ..)
            | Rim(b, _)
            | Split(b, ..) => self.support(b),
            Slice(q) => {
                let [a, b] = [q.at(0.5, 0.), q.at(0.5, 1.)];
                match q.surface {
                    Rail::Wall(r) => self.support(Band {
                        a: [r, a[2]],
                        b: [r, b[2]],
                        center: None,
                    }),
                    Rail::Line(z, m, k) if k != 0. => self.drill(s, 0., z, m, q.r),
                    Rail::Line(z, ..) => (self.plane([0., 0., z], Z, X), a[0] > b[0]),
                }
            }
            Window(b, ..) => self.support(b),
            Tunnel(c, _) => self.drill(s, c.offset, c.tool.z, c.slope, c.tool.r),
            Side { y, .. } => (
                self.plane(s.map([0., y, 0.]), s.map([0., -1., 0.]), Z),
                true,
            ),
            Barrel { span, add, .. } => {
                if span.tool.slope != 0. {
                    return (
                        self.drill(s, 0., span.tool.z, span.tool.slope, span.tool.r)
                            .0,
                        add,
                    );
                }
                let axis = self.axis([0., 0., span.tool.z], s.map(X), Z);
                (
                    self.entity(format!(
                        "CYLINDRICAL_SURFACE('',#{axis},{})",
                        real(span.tool.r)
                    )),
                    add,
                )
            }
            Lid { end, span, .. } if span.tool.slope != 0. => (
                self.plane(
                    s.map(span.lip(end, 0., 0.)),
                    unit(s.map([1., 0., span.tool.slope])),
                    s.map([0., 1., 0.]),
                ),
                true,
            ),
            Lid { end, .. } => (self.plane(s.map([end, 0., 0.]), s.map(X), Z), true),
        }
    }
    pub(crate) fn radial(&mut self, label: &str, n: &Network, mirror: bool) -> Result<Id> {
        let mut graph = Graph::default();
        let mut faces = vec![];
        let mut incidence = BTreeMap::new();
        for (i, s) in n.sectors(mirror).enumerate() {
            for &p in n.faces(s, &n.patches) {
                let Some(p) = s.local(p, n.beta) else {
                    continue;
                };
                // A complete band needs only two faces. Subdivide its
                // bordering circle solely where adjacent sectors need it.
                let full = if let Skin(b, None) = p { Some(b) } else { None };
                if full.is_some() && i >= 2 {
                    continue;
                }
                let beta = if full.is_some() { PI } else { n.beta };
                let at = |u, v| n.placed(s, p, beta, u, v);
                let mut ring = vec![];
                for k in 0..4 {
                    let point = |t| match k {
                        0 => at(t, 0.),
                        1 => at(1., t),
                        2 => at(1. - t, 1.),
                        _ => at(0., 1. - t),
                    };
                    if let Border(_, _, knots) = p {
                        if k == 3 && knots[1] > 0. {
                            let mut last = 0.;
                            for t in knots.into_iter().rev().map(|a| 1. - a).chain([1.]) {
                                if t > last {
                                    if let Some(id) = graph.edge(
                                        self,
                                        |u| point(last + (t - last) * u),
                                        Trace::Line,
                                    )? {
                                        ring.push(id)
                                    }
                                    last = t
                                }
                            }
                            continue;
                        }
                    }
                    if let Some(t) = p.knot(k) {
                        for (a, b) in [(0., t), (t, 1.)] {
                            if let Some(id) =
                                graph.edge(self, |u| point(a + u * (b - a)), Trace::Line)?
                            {
                                ring.push(id)
                            }
                        }
                        continue;
                    }
                    let (count, offset) = latitude(n, p, k, i, mirror);
                    if count > 1 || offset.is_some() {
                        let den = f64::from(count);
                        let mut last = 0.;
                        for j in 0..count + u8::from(offset.is_some()) {
                            let end = match offset {
                                Some(f) if j < count => {
                                    (f64::from(j) + if j % 2 == 0 { f } else { 1. - f }) / den
                                }
                                _ => 1.,
                            };
                            let arc = |t| {
                                point(if offset.is_some() {
                                    last + t * (end - last)
                                } else {
                                    (f64::from(j) + t) / den
                                })
                            };
                            if let Some(id) =
                                graph.edge(self, arc, Trace::Arc([0., 0., arc(0.)[2]]))?
                            {
                                ring.push(id)
                            }
                            last = end;
                        }
                        continue;
                    }
                    let mid = point(0.5);
                    let trace = match p {
                        Blend(..) | Clipped(_) | Bridge(_) => Trace::Smooth,
                        Channel(_) if k % 2 == 1 => Trace::Smooth,
                        Flank(..) if k == 3 => Trace::Smooth,
                        Rim(b, _) if k == 3 && b.conical() => Trace::Trim(s.map(X)),
                        Side { walls, .. }
                            if k % 2 == 1 && walls[usize::from(k == 1)].conical() =>
                        {
                            Trace::Trim(s.map(X))
                        }
                        Slice(q)
                            if k % 2 == 1
                                && (q.surface.tool() || q.ends[usize::from(k == 1)].tool()) =>
                        {
                            Trace::Trim(s.map(X))
                        }
                        Slice(..) if k % 2 == 1 => Trace::Arc([0., 0., mid[2]]),
                        Flank(..) | Wrap(_) | Sweep(..) | Border(..) | Skin(..) | Base(..)
                        | Floor(..) | Rim(..) | Split(..)
                            if k % 2 == 0 =>
                        {
                            Trace::Arc([0., 0., mid[2]])
                        }
                        Window(b, c, zone) if k % 2 == 0 => {
                            let bottom = (b.a[1] < b.b[1]) == (k == 0);
                            let outside = zone != 0 && (zone < 0) == bottom;
                            if outside || c.slope == 0. {
                                Trace::Arc([0., 0., mid[2]])
                            } else {
                                Trace::Trim(s.map(X))
                            }
                        }
                        Window(_, c, zone) if k == 3 && (zone == 0 || c.offset != 0.) => {
                            Trace::Trim(s.map(X))
                        }
                        Tunnel(..) if k % 2 == 1 => Trace::Trim(s.map(X)),
                        Wrap(_) | Skin(_, Some(_)) | Split(_, _, Some(_)) if k == 3 => {
                            Trace::Trim(s.map(X))
                        }
                        Skin(b, _) if b.center.is_some() => {
                            let [r, z] = b.center.unwrap();
                            let a = r / mid[0].hypot(mid[1]);
                            Trace::Arc([a * mid[0], a * mid[1], z])
                        }
                        Lid { end, span, bore } if k % 2 == 1 => {
                            let ring = if k == 1 { span } else { bore };
                            Trace::Arc(s.map(ring.lip(end, 0., 0.)))
                        }
                        Barrel {
                            span,
                            end: Some(end),
                            ..
                        } if k == 1 => Trace::Arc(s.map(span.lip(end, 0., 0.))),
                        Barrel { .. } if k % 2 == 1 => Trace::Trim(s.map(X)),
                        _ => Trace::Line,
                    };
                    if let Some(id) = graph.edge(self, point, trace)? {
                        ring.push(id)
                    }
                }
                if s.reflected != p.reversed() {
                    ring = reverse(&ring)
                }
                for &e in &ring {
                    if incidence.insert(e, ()).is_some() {
                        return Err("duplicate radial edge".into());
                    }
                }
                let support = if let Clipped(n) = p {
                    n.bridge().map_or(p, Bridge)
                } else {
                    p
                };
                let fitted = match support {
                    // Fit the full regular support and let the shared cut edge
                    // trim it. The eased boundary has zero angular speed at
                    // the crossing, which would make a fitted strip singular.
                    Clipped(n) => Some(Vec::from(controls::<3>(|j, t| {
                        s.map(n.span.poles(n.wall, n.width, t)[j])
                    })?)),
                    Blend(span, wall, d, stop) => Some(Vec::from(controls::<3>(|j, t| {
                        s.map(span.trimmed(wall, d, stop, t)[j])
                    })?)),
                    Bridge(sheet) => {
                        Some(Vec::from(controls::<4>(|j, t| s.map(sheet.poles(t)[j]))?))
                    }
                    _ => None,
                };
                let (surf, sense) = if let Some(rails) = fitted {
                    let count = rails.len();
                    let order = count - 1;
                    let (degree, mult, at) = knots(rails[0].len());
                    let rows = rails
                        .into_iter()
                        .map(|rail| {
                            let ids = rail.into_iter().map(|v| self.point(v)).collect::<Vec<_>>();
                            format!("({})", refs(&ids))
                        })
                        .collect::<Vec<_>>();
                    let id=self.entity(format!("B_SPLINE_SURFACE_WITH_KNOTS('',{order},{degree},({}),.UNSPECIFIED.,.F.,.F.,.F.,({count},{count}),({mult}),(0.,1.),({at}),.UNSPECIFIED.)",rows.join(",")));
                    (id, s.reflected)
                } else {
                    self.sheet(p, s)
                };
                faces.push(self.face(surf, &[ring], sense));
            }
        }
        if incidence.keys().any(|e| !incidence.contains_key(&-e)) {
            return Err("open radial boundary".into());
        }
        let shell = self.entity(format!("CLOSED_SHELL('',({}))", refs(&faces)));
        Ok(self.entity(format!("MANIFOLD_SOLID_BREP('{label}',#{shell})")))
    }
}
