//! Split the revolution at ±Y. The +X half owns both opening wires.
//! Signed edge IDs give opposite traversal on the joined surface.
mod fit;
mod formed;
mod groove;
mod prism;
mod radial;
mod sweep;
use super::*;
use crate::{
    mesh::{cross, dot, sub},
    turn::{Band, Body, Mount, Rz, Tube},
    Result,
};
use fit::{controls, knots};
use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2 as HALF, PI};

const HALF_OVAL: [(f64, f64, f64); 5] = [
    (0., -1., 1.),
    (1., -1., FRAC_1_SQRT_2),
    (1., 0., 1.),
    (1., 1., FRAC_1_SQRT_2),
    (0., 1., 1.),
];

fn vec3([r, z]: Rz, i: usize) -> Point {
    [0., if i == 0 { -r } else { r }, z]
}
fn unit(v: Point) -> Point {
    let h = dot(v, v).sqrt();
    v.map(|x| x / h)
}
#[derive(Clone, Copy)]
struct Circle {
    vertices: [Id; 2],
    half: [Id; 2],
}
// The two sides of each clipped meridian meet the next band at
// exactly the same vertices. Only the exposed latitude arcs survive.
struct Seat {
    caps: [Id; 2],
    sides: Vec<[Id; 2]>,
    knots: Vec<[Id; 2]>,
    previous: Option<[Id; 2]>,
}
impl Seat {
    // An interior band is split into two faces. A first or last
    // band instead wraps around the end of the opening.
    fn clip(
        &mut self,
        writer: &mut Writer,
        j: usize,
        b_end: Rz,
        [lo, hi]: [Circle; 2],
        seams: [Id; 2],
        bounds: &mut Vec<Ring>,
    ) -> Option<Ring> {
        let [l, r] = self.sides[j];

        let [b, d] = self.caps;
        let left = self.previous;
        let right = self.knots.get(j).map(|v| {
            let axis = writer.axis([0., 0., b_end[1]], Z, X);
            let c = writer.entity(format!("CIRCLE('',#{axis},{})", real(b_end[0])));
            [
                writer.edge(hi.vertices[0], v[0], c),
                writer.edge(v[1], hi.vertices[1], c),
            ]
        });
        self.previous = right;
        let [a, c] = seams;
        match (left, right) {
            (None, None) => bounds.push(vec![l, d, -r, -b]),
            (None, Some([x, y])) => bounds[0] = vec![lo.half[0], c, -y, -r, -b, l, -x, -a],
            (Some([x, y]), None) => bounds[0] = vec![x, l, d, -r, y, c, -hi.half[0], -a],
            (Some([x, y]), Some([u, v])) => {
                bounds[0] = vec![x, l, -u, -a];
                return Some(vec![y, c, -v, -r]);
            }
        }
        None
    }
}
impl Writer {
    fn latitude(&mut self, p: Rz) -> Option<Circle> {
        let [r, z] = p;
        if r == 0. {
            return None;
        }
        let vertices = [0, 1].map(|i| self.vertex(vec3(p, i)));
        let a = self.axis([0., 0., z], Z, X);
        let curve = self.entity(format!("CIRCLE('',#{a},{})", real(r)));
        let half = [0, 1].map(|i| self.edge(vertices[i], vertices[1 - i], curve));
        Some(Circle { vertices, half })
    }
    fn support(&mut self, b: Band) -> (Id, bool) {
        let [x, z] = b.a;
        let [y, w] = b.b;
        if let Some([r, h]) = b.center {
            let a = self.axis([0., 0., h], Z, X);
            let turn = (x - r) * (w - h) - (z - h) * (y - r);
            let minor = (x - r).hypot(z - h);
            let radii = format!("#{a},{},{}", real(r), real(minor));
            let surface = if minor > r {
                format!("DEGENERATE_TOROIDAL_SURFACE('',{radii},.T.)")
            } else {
                format!("TOROIDAL_SURFACE('',{radii})")
            };
            (self.entity(surface), turn > 0.)
        } else if x == y {
            let a = self.axis([0., 0., z], Z, X);
            (
                self.entity(format!("CYLINDRICAL_SURFACE('',#{a},{})", real(x))),
                w > z,
            )
        } else {
            let slope = (y - x) / (w - z);
            let a = self.axis([0., 0., z], [0., 0., slope.signum()], X);
            (
                self.entity(format!(
                    "CONICAL_SURFACE('',#{a},{},{})",
                    real(x),
                    real(slope.abs().atan())
                )),
                w > z,
            )
        }
    }
    pub(super) fn turn(&mut self, label: &str, body: &Body) -> Result<Id> {
        let mut faces = vec![];
        let mut seat = None;
        let mut anchors: [Ring; 2] = Default::default();
        let mut ports = [vec![], vec![]];
        let mount = body.pad.as_deref();
        if let Some(m) = mount {
            if let Some((i, _)) = &m.drill {
                for &cut in m.cuts() {
                    let ends = self.port(m.pad, body.bands[*i], cut, &mut faces)?;
                    for (list, wire) in ports.iter_mut().zip(ends) {
                        list.push(wire);
                    }
                }
            }
        }
        let start = body.bands[0].a;
        let first = self.latitude(start);
        let mut prev = first;
        for (k, &b) in body.bands.iter().enumerate() {
            let next = if k + 1 == body.bands.len() && b.b == start {
                first
            } else {
                self.latitude(b.b)
            };
            if b.center.is_none() && b.a[1] == b.b[1] {
                let plane = self.plane([0., 0., b.a[1]], Z, X);
                let up = b.a[0] > b.b[0];
                let rings = [prev, next]
                    .into_iter()
                    .flatten()
                    .map(|c| c.half.to_vec())
                    .collect::<Vec<_>>();
                let mut bounds = if up {
                    rings
                } else {
                    rings.into_iter().rev().map(|r| reverse(&r)).collect()
                };
                if bounds.len() == 2 {
                    bounds[1] = reverse(&bounds[1])
                }
                faces.push(self.face(plane, &bounds, up));
            } else {
                let lo = prev.ok_or("STEP cannot turn an apex")?;
                let hi = next.ok_or("STEP cannot turn an apex")?;
                let (surf, sense) = self.support(b);
                let seams = [0, 1].map(|i| {
                    let [a, z] = [b.a, b.b].map(|q| vec3(q, i));
                    let c = if let Some(q) = b.center {
                        let o = vec3(q, i);
                        let v = sub(a, o);
                        let axis = self.axis(o, unit(cross(v, sub(z, o))), unit(v));
                        self.entity(format!("CIRCLE('',#{axis},{})", real(dot(v, v).sqrt())))
                    } else {
                        self.line(a, unit(sub(z, a)))
                    };
                    self.edge(lo.vertices[i], hi.vertices[i], c)
                });
                for i in 0..2 {
                    let mut bounds = vec![vec![lo.half[i], seams[1 - i], -hi.half[i], -seams[i]]];
                    if i == 0 {
                        if let Some((ids, tube)) = body.joint().filter(|(ids, _)| ids.contains(&k))
                        {
                            if k == ids[0].min(ids[1]) {
                                anchors = self.bend(tube, &mut faces, tube.profile_arc())?;
                            }
                            for (id, trim) in ids.into_iter().zip(&mut anchors) {
                                if id == k {
                                    bounds.push(std::mem::take(trim));
                                }
                            }
                        }
                        if let Some(m) = mount {
                            if m.drill.as_ref().is_some_and(|(id, _)| *id == k) {
                                bounds.append(&mut ports[1]);
                            }
                            if m.first == k {
                                seat = Some(self.pad(m, &mut faces, &mut ports[0], false)?);
                            }
                            if let Some(clamp) = &mut seat {
                                let j = k - m.first;
                                if j < clamp.sides.len() {
                                    if let Some(other) =
                                        clamp.clip(self, j, b.b, [lo, hi], seams, &mut bounds)
                                    {
                                        faces.push(self.face(surf, &[other], sense));
                                    }
                                }
                            }
                        }
                    }
                    faces.push(self.face(surf, &bounds, sense))
                }
            }
            prev = next;
        }
        let shell = self.entity(format!("CLOSED_SHELL('',({}))", refs(&faces)));
        Ok(self.entity(format!("MANIFOLD_SOLID_BREP('{label}',#{shell})")))
    }
    fn spline(&mut self, a: Id, b: Id, poles: Vec<Point>) -> Id {
        let ids = poles.into_iter().map(|p| self.point(p)).collect::<Vec<_>>();
        self.spline_ids(a, b, &ids, fit::DEG)
    }
    fn spline_ids(&mut self, a: Id, b: Id, ids: &[Id], degree: usize) -> Id {
        self.spline_basis(a, b, ids, &fit::knots_for(ids.len(), degree))
    }
    fn spline_basis(&mut self, a: Id, b: Id, ids: &[Id], (degree, mult, at): &fit::Basis) -> Id {
        let c=self.entity(format!("B_SPLINE_CURVE_WITH_KNOTS('',{degree},({}),.UNSPECIFIED.,.F.,.F.,({mult}),({at}),.UNSPECIFIED.)",refs(ids)));
        self.edge(a, b, c)
    }
    // Two exact quarter arcs in the first parameter and one fitted
    // family with common knots in the other parameter.
    fn rational_half(
        &mut self,
        n: usize,
        seams: Option<(&fit::Basis, &[Id], &[Id])>,
        pole: impl Fn(usize, f64, f64) -> Point,
    ) -> Id {
        let fallback;
        let (degree, mult, at) = match seams {
            Some((basis, _, _)) => basis,
            None => {
                fallback = fit::knots(n);
                &fallback
            }
        };
        let mut rows = vec![];
        let mut weights = vec![];
        for (q, v, w) in HALF_OVAL {
            // Boundary rows are the very same curves as the longitudinal
            // edges. Reuse their point IDs even when the writer cache fills.
            let ids = if let Some((_, a, b)) = seams.filter(|_| q == 0.) {
                refs(if v < 0. { a } else { b })
            } else {
                refs(
                    &(0..n)
                        .map(|j| self.point(pole(j, q, v)))
                        .collect::<Vec<_>>(),
                )
            };
            rows.push(format!("({ids})"));
            let weight = if seams.is_some() && w == 1. {
                "1.".into()
            } else {
                real(w)
            };
            weights.push(format!("({})", vec![weight; n].join(",")));
        }
        self.entity(format!("(BOUNDED_SURFACE() B_SPLINE_SURFACE(2,{degree},({}),.UNSPECIFIED.,.F.,.F.,.F.) B_SPLINE_SURFACE_WITH_KNOTS((3,2,3),({mult}),(0.,1.,2.),({at}),.UNSPECIFIED.) GEOMETRIC_REPRESENTATION_ITEM() RATIONAL_B_SPLINE_SURFACE(({})) REPRESENTATION_ITEM('') SURFACE())",rows.join(","),weights.join(",")))
    }
    fn bend(&mut self, t: Tube, faces: &mut Vec<Id>, exact_arc: bool) -> Result<[Ring; 2]> {
        let [begin, end] = t.ends(0., t.r);
        let y = [-t.r, t.r];
        let lo = y.map(|v| self.vertex(t.point(begin, 0., v)));
        let hi = y.map(|v| self.vertex(t.point(end, 0., v)));
        enum Bend {
            Torus(Id),
            Fitted([Vec<Point>; 2]),
        }
        let (seams, surface) = if exact_arc && t.rx == t.rz {
            let axis = self.axis([t.x, 0., t.z], [0., -1., 0.], [-1., 0., 0.]);
            let surf = self.entity(format!(
                "TOROIDAL_SURFACE('',#{axis},{},{})",
                real(t.rx),
                real(t.r)
            ));
            let seams = std::array::from_fn::<_, 2, _>(|i| {
                let a = self.axis([t.x, y[i], t.z], [0., -1., 0.], [-1., 0., 0.]);
                let c = self.entity(format!("CIRCLE('',#{a},{})", real(t.rx)));
                self.edge(lo[i], hi[i], c)
            });
            (seams, Bend::Torus(surf))
        } else {
            let rails = controls::<2>(|i, u| {
                t.point(
                    if !t.symmetric() {
                        begin + u * (end - begin)
                    } else {
                        (2. * u - 1.) * end
                    },
                    0.,
                    y[i],
                )
            })?;
            let seams =
                std::array::from_fn::<_, 2, _>(|i| self.spline(lo[i], hi[i], rails[i].clone()));
            let offsets =
                controls::<2>(|i, u| t.point((u - 0.5) * PI, if i == 0 { t.r } else { -t.r }, 0.))?;
            (seams, Bend::Fitted(offsets))
        };
        let mut holes = [vec![], vec![]];
        for i in 0..2 {
            let sign = if i == 0 { 1. } else { -1. };
            let surf = match &surface {
                Bend::Torus(surf) => *surf,
                Bend::Fitted([outer, inner]) => {
                    // Two opposite offsets determine every in-plane point by linear
                    // interpolation. Circular sections are rational quadratic arcs.

                    self.rational_half(outer.len(), None, |j, q, v| {
                        let (a, b) = (outer[j], inner[j]);
                        let mut p =
                            std::array::from_fn(|k| (a[k] + b[k] + sign * q * (a[k] - b[k])) / 2.);
                        p[1] = v * sign * t.r;
                        p
                    })
                }
            };
            let [bottom, top] = controls::<2>(|j, u| {
                let (s, c) = (PI * u - HALF).sin_cos();
                let (q, y) = (sign * c * t.r, sign * s * t.r);
                t.point(t.ends(q, y)[j], q, y)
            })?;
            let a = self.spline(lo[i], lo[1 - i], bottom);
            let b = self.spline(hi[i], hi[1 - i], top);
            holes[0].push(-a);
            holes[1].push(b);
            faces.push(self.face(surf, &[vec![a, seams[1 - i], -b, -seams[i]]], true));
        }
        holes[0].reverse();
        Ok(holes)
    }
}

impl Writer {
    fn port(
        &mut self,
        p: crate::turn::Pad,
        b: Band,
        c: crate::turn::Cut,
        faces: &mut Vec<Id>,
    ) -> Result<[Ring; 2]> {
        let (r, z) = (c.diameter.mm() / 2., c.z.mm());
        self.tunnel(
            r,
            z,
            [false, false],
            |inside, y, z| p.port(inside.then_some(b), y, z),
            faces,
        )
    }
    fn tunnel(
        &mut self,
        r: f64,
        z: f64,
        planar: [bool; 2],
        at: impl Fn(bool, f64, f64) -> Point,
        faces: &mut Vec<Id>,
    ) -> Result<[Ring; 2]> {
        let mut opening = |inside| {
            let point = |t: f64| at(inside, r * t.cos(), z + r * t.sin());
            let [u, v] = [0., PI].map(|a| self.vertex(point(a)));
            if planar[usize::from(inside)] {
                let axis = self.axis(at(inside, 0., z), X, [0., 1., 0.]);
                let c = self.entity(format!("CIRCLE('',#{axis},{})", real(r)));
                return Ok(([u, v], [self.edge(u, v, c), self.edge(v, u, c)]));
            }
            let [a, h] = controls::<2>(|i, t| point((i as f64 + t) * PI))?;
            Ok::<_, String>(([u, v], [self.spline(u, v, a), self.spline(v, u, h)]))
        };
        let (lo, w) = opening(true)?;
        let (hi, h) = opening(false)?;
        let rails = [0, 1].map(|i| {
            let line = self.line(at(true, [r, -r][i], z), X);
            self.edge(lo[i], hi[i], line)
        });
        let axis = self.axis([0., 0., z], X, [0., 1., 0.]);
        let wall = self.entity(format!("CYLINDRICAL_SURFACE('',#{axis},{})", real(r)));
        for i in 0..2 {
            faces.push(self.face(wall, &[vec![rails[i], h[i], -rails[1 - i], -w[i]]], false))
        }
        Ok([reverse(&h), w.to_vec()])
    }
    fn pad(
        &mut self,
        mount: &Mount,
        faces: &mut Vec<Id>,
        ports: &mut Vec<Ring>,
        flat: bool,
    ) -> Result<Seat> {
        let p = mount.pad;
        let mut cap = |z, wall_r: f64| {
            let root = if flat {
                wall_r
            } else {
                (wall_r * wall_r - p.r * p.r).sqrt()
            };
            let circle = self.axis([p.x, 0., z], Z, X);
            let planes = self.plane([0., 0., z], Z, X);
            let mut arc = |x: f64, r: f64, axis: Id| {
                let [a, b] = [-r, r].map(|y| self.vertex([x, y, z]));
                let c = self.entity(format!("CIRCLE('',#{axis},{})", real(r)));
                ([a, b], self.edge(a, b, c), c)
            };
            let nose = arc(p.x, p.r, circle);
            let bore = (p.bore > 0.).then(|| arc(p.x, p.bore, circle));
            let axis = (!flat).then(|| self.axis([0., 0., z], Z, X));
            let wall = [-p.r, p.r].map(|y| self.vertex([root, y, z]));
            let c = if let Some(axis) = axis {
                self.entity(format!("CIRCLE('',#{axis},{})", real(wall_r)))
            } else {
                self.line([root, -p.r, z], [0., 1., 0.])
            };
            let contact = self.edge(wall[0], wall[1], c);
            let sides = std::array::from_fn::<_, 2, _>(|i| {
                let l = self.line([root, [-p.r, p.r][i], z], X);
                self.edge(wall[i], nose.0[i], l)
            });
            let mut wires = vec![vec![sides[0], nose.1, -sides[1], -contact]];
            let bore = bore.map(|([a, b], first, c)| {
                let second = self.edge(b, a, c);
                wires.push(vec![-second, -first]);
                ([a, b], [first, second])
            });
            let up = z == p.high;
            if !up {
                wires = wires.into_iter().map(|w| reverse(&w)).collect();
            }
            faces.push(self.face(planes, &wires, up));
            ([wall, nose.0], sides, nose.1, contact, bore)
        };
        let (lo, a, n, b, h) = cap(p.low, mount.contact[0].at(0.)[0]);
        let (hi, c, m, d, k) = cap(p.high, mount.contact.last().unwrap().at(1.)[0]);
        let mut start = lo[0];
        let mut sides = Vec::new();
        let mut knots = Vec::new();
        for (i, span) in mount.contact.iter().enumerate() {
            let end = if i + 1 == mount.contact.len() {
                hi[0]
            } else {
                let v = [-p.r, p.r].map(|y| self.vertex(span.root(1., y)));
                knots.push(v);
                v
            };
            let mut side = [0; 2];
            for (j, y) in [-p.r, p.r].into_iter().enumerate() {
                side[j] = if span.band.a[0] == span.band.b[0] {
                    let line = self.line(
                        if flat {
                            [p.wall, y, p.low]
                        } else {
                            span.root(0., y)
                        },
                        Z,
                    );
                    self.edge(start[j], end[j], line)
                } else {
                    let [path] = controls::<1>(|_, u| span.root(u, y))?;
                    self.spline(start[j], end[j], path)
                };
            }
            sides.push(side);
            start = end;
        }
        let mut vertical = |x, r: f64, u: [Id; 2], v: [Id; 2]| {
            std::array::from_fn::<_, 2, _>(|i| {
                let l = self.line([x, [-r, r][i], p.low], Z);
                self.edge(u[i], v[i], l)
            })
        };
        let nose = vertical(p.x, p.r, lo[1], hi[1]);
        let bore = h
            .zip(k)
            .map(|(l, u)| (l.1, u.1, vertical(p.x, p.bore, l.0, u.0)));
        for i in 0..2 {
            let plane = self.plane([0., [-p.r, p.r][i], p.low], [0., -1., 0.], X);
            let mut ring = vec![a[i], nose[i], -c[i]];
            ring.extend(sides.iter().rev().map(|s| -s[i]));
            faces.push(self.face(plane, &[if i == 0 { ring } else { reverse(&ring) }], i == 0))
        }
        let axis = self.axis([p.x, 0., p.low], Z, X);
        let surface = self.entity(format!("CYLINDRICAL_SURFACE('',#{axis},{})", real(p.r)));
        let mut wires = vec![vec![n, nose[1], -m, -nose[0]]];
        wires.append(ports);
        faces.push(self.face(surface, &wires, true));
        if let Some((u, v, w)) = bore {
            let surf = self.entity(format!("CYLINDRICAL_SURFACE('',#{axis},{})", real(p.bore)));
            for i in 0..2 {
                faces.push(self.face(surf, &[vec![w[i], v[i], -w[1 - i], -u[i]]], false))
            }
        }
        Ok(Seat {
            caps: [b, d],
            sides,
            knots,
            previous: None,
        })
    }
}

impl Writer {
    pub(super) fn enclosure(&mut self, label: &str, s: &crate::turn::wall::Resolved) -> Result<Id> {
        use crate::turn::wall::{Hole, Patch, Skin};
        let mut faces = vec![];
        let mut outer = vec![];
        let mut inner = vec![];
        let [wall, back] = s.skins;
        for patch in &s.sides {
            let mut drill = |writer: &mut Writer, h: Hole, front: Skin| -> Result<Ring> {
                let [a, b] = writer.tunnel(
                    h.r,
                    h.z,
                    [front.radius.is_none(), back.radius.is_none()],
                    |inside, y, z| if inside { back } else { front }.at(y, z),
                    &mut faces,
                )?;
                inner.push(b);
                Ok(a)
            };
            match patch {
                Patch::Grip(t) => outer.extend(self.bend(*t, &mut faces, true)?),
                Patch::Hole(h) => outer.push(drill(self, *h, wall)?),
                Patch::Pad(p, cuts) => {
                    let mut ports = vec![];
                    for h in cuts {
                        ports.push(drill(self, *h, p.nose())?);
                    }
                    let seat = self.pad(
                        &Mount::straight(*p),
                        &mut faces,
                        &mut ports,
                        s.plan.depth.is_some(),
                    )?;
                    let [l, r] = seat.sides[0];
                    let [b, d] = seat.caps;
                    outer.push(vec![l, d, -r, -b])
                }
            }
        }
        let h = s.plan.height.mm();
        let mut top = vec![];
        for (i, wires) in [outer, inner].into_iter().enumerate() {
            let (z, r, depth) = s.section(i == 1);
            let profile = match depth {
                Some(d) => Outline::Polygon(crate::outline::rectangle(-r, r, d, 0., 0.)),
                None => Outline::Round(r),
            };
            let base = [0., 0., z];
            let sides = self.trimmed_walls(base, h - z, profile, i == 0, Some(wires));
            faces.extend(sides.sides);
            let bottom = self.plane(base, Z, X);
            faces.push(self.face(bottom, &[sides.low], i == 1));
            top.push(sides.high)
        }
        let plane = self.plane([0., 0., h], Z, X);
        faces.push(self.face(plane, &top, true));
        let shell = self.entity(format!("CLOSED_SHELL('',({}))", refs(&faces)));
        Ok(self.entity(format!("MANIFOLD_SOLID_BREP('{label}',#{shell})")))
    }
}
