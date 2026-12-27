//! Prismatic boundaries, lifted trim curves and spherical seats.
mod dish;
mod drill;
use super::{
    radial::{Graph, Trace},
    *,
};
use crate::turn::prism::Boundary;

impl Writer {
    // A round replaces the four inset walls. The two cap loops are
    // already oriented in the output frame, including reflected cuts.
    fn rounded_faces(
        &mut self,
        round: crate::turn::prism::round::Round,
        graph: &mut Graph,
    ) -> Result<Vec<(Id, Ring)>> {
        use crate::turn::prism::round::Patch::*;
        let mut faces = vec![];
        let add = |a: Point, b: Point| std::array::from_fn(|i| a[i] + b[i]);
        let r = round.radius;
        let at = |p, u: Point| add(p, u.map(|x| r * x));
        for patch in round.patches() {
            let (surface, points, centers) = match patch {
                Flat(p, u, v) => (
                    self.plane(p, unit(cross(u, v)), unit(u)),
                    vec![p, add(p, u), add(add(p, u), v), add(p, v)],
                    vec![None; 4],
                ),
                Strip(p, u, v, w) => {
                    let q = add(p, w);
                    let axis = self.axis(p, unit(w), u);
                    let surface =
                        self.entity(format!("CYLINDRICAL_SURFACE('',#{axis},{})", real(r)));
                    (
                        surface,
                        vec![at(p, u), at(p, v), at(q, v), at(q, u)],
                        vec![Some(p), None, Some(q), None],
                    )
                }
                Corner(p, u, v, w) => {
                    // Place both poles and the parameter seam outside the octant.
                    let axis = self.axis(p, unit(sub(u, v)), w.map(|x| -x));
                    let surface = self.entity(format!("SPHERICAL_SURFACE('',#{axis},{})", real(r)));
                    (
                        surface,
                        vec![at(p, u), at(p, v), at(p, w)],
                        vec![Some(p); 3],
                    )
                }
            };
            let mut ring = vec![];
            for (i, center) in centers.into_iter().enumerate() {
                let (a, b) = (points[i], points[(i + 1) % points.len()]);
                let edge = graph.edge(
                    self,
                    |t| {
                        if t == 0. {
                            return a;
                        }
                        if t == 1. {
                            return b;
                        }
                        if let Some(p) = center {
                            let (s, c) = (std::f64::consts::FRAC_PI_2 * t).sin_cos();
                            add(p, add(sub(a, p).map(|x| x * c), sub(b, p).map(|x| x * s)))
                        } else {
                            add(a, sub(b, a).map(|x| x * t))
                        }
                    },
                    center.map_or(Trace::Line, Trace::Arc),
                )?;
                ring.push(edge.ok_or("collapsed round edge")?);
            }
            faces.push((surface, ring));
        }
        Ok(faces)
    }

    pub(crate) fn composite(
        &mut self,
        label: &str,
        c: &crate::turn::Composite,
        mirror: bool,
    ) -> Result<Id> {
        if let Some(b) = c.layered() {
            return self.prisms(label, b, mirror);
        }
        let flip = |[x, y, z]: Point| [x, if mirror { -y } else { y }, z];
        let mut graph = Graph::default();
        let mut faces = vec![];
        if let Some(clip) = &c.clip {
            self.clipped_faces(clip, mirror, &mut graph, &mut faces)?;
        } else if let Some(cuts) = &c.exit {
            let stations = self.exits(cuts, &c.bores, mirror, &mut graph, &mut faces)?;
            self.drill_faces(&c.bores, mirror, &mut graph, &mut faces, stations)?;
        } else {
            let mut holes = self.drill_faces(&c.bores, mirror, &mut graph, &mut faces, vec![])?;
            for (i, (frame, b)) in c.patches.iter().enumerate() {
                let point = |p| flip(frame.point(p));
                let [u, _, n] = frame.axes.map(flip);
                for (j, f) in b.faces.iter().enumerate() {
                    let mut loops = vec![];
                    for wire in &f.rings {
                        let mut ring = vec![];
                        for &e in wire {
                            let [x, y] = e.center;
                            let trace = if e.angle == 0. {
                                Trace::Line
                            } else {
                                Trace::Arc(point([x, y, e.a[2]]))
                            };
                            ring.push(
                                graph
                                    .edge(self, |t| point(e.at(t)), trace)?
                                    .ok_or("collapsed solid edge")?,
                            );
                        }
                        loops.push(if mirror { reverse(&ring) } else { ring })
                    }
                    loops.extend(holes.remove(&(i, j)).unwrap_or_default());
                    let e = f.rings[0][0];
                    let (surface, sense) = if let Some(up) = f.cap {
                        (self.plane(point(e.a), n, u), up)
                    } else {
                        let [x, y] = e.center;
                        let axis = self.axis(point([x, y, e.a[2]]), n, u);
                        let r = (e.a[0] - x).hypot(e.a[1] - y);
                        (
                            self.entity(format!("CYLINDRICAL_SURFACE('',#{axis},{})", real(r))),
                            e.angle > 0.,
                        )
                    };
                    faces.push(self.face(surface, &loops, sense));
                }
            }
        }
        let shell = self.entity(format!("CLOSED_SHELL('',({}))", refs(&faces)));
        Ok(self.entity(format!("MANIFOLD_SOLID_BREP('{label}',#{shell})")))
    }
    pub(crate) fn prisms(&mut self, label: &str, body: &Boundary, mirror: bool) -> Result<Id> {
        self.panel(label, body, mirror, None)
    }

    fn deck(&mut self, grid: &[Vec<Point>], z: f64, mirror: bool) -> Id {
        let nx = grid[0].len();
        let ny = grid.len();
        let rows = (0..nx)
            .map(|i| {
                let mut points: Vec<_> = grid
                    .iter()
                    .map(|row| {
                        let [x, y, h] = row[i];
                        self.point([x, if mirror { -y } else { y }, h + z])
                    })
                    .collect();
                if mirror {
                    points.reverse()
                }
                format!("({})", refs(&points))
            })
            .collect::<Vec<_>>()
            .join(",");
        self.entity(format!("B_SPLINE_SURFACE_WITH_KNOTS('',{},{},({rows}),.UNSPECIFIED.,.F.,.F.,.F.,({nx},{nx}),({ny},{ny}),(0.,1.),(0.,1.),.UNSPECIFIED.)",nx-1,ny-1))
    }

    pub(crate) fn panel(
        &mut self,
        label: &str,
        body: &Boundary,
        mirror: bool,
        panel: Option<&crate::turn::Panel>,
    ) -> Result<Id> {
        let reflect = |[x, y, z]: Point| [x, if mirror { -y } else { y }, z];
        let mut graph = Graph::default();
        let mut faces = vec![];
        let mut uses = std::collections::BTreeSet::new();
        for (id, rings) in body.regions()? {
            let f = &body.faces[id];
            if body.rounding.is_some_and(|r| r.replaces(f)) {
                continue;
            }
            let mut loops = vec![];
            for wire in &rings {
                let mut ring = vec![];
                for &e in wire {
                    let meridian = f.bend.as_deref().filter(|_| e.angle == 0.);
                    let trace = if let Some(b) = meridian {
                        let [r, h] = b.center.unwrap();
                        let [x, y, _] = e.a;
                        let s = r / x.hypot(y);
                        Trace::Arc(reflect([x * s, y * s, h]))
                    } else if e.a[2] == e.b[2] && panel.is_some_and(|p| p.follows(e.a[2])) {
                        Trace::Smooth
                    } else if e.angle == 0. {
                        Trace::Line
                    } else {
                        Trace::Arc(if e.center == [0.; 2] {
                            [0., 0., e.a[2]]
                        } else {
                            reflect([e.center[0], e.center[1], e.a[2]])
                        })
                    };
                    ring.push(
                        graph
                            .edge(
                                self,
                                |t| {
                                    let v =
                                        meridian.map_or_else(|| e.at(t), |b| b.meridian(e.a, t));
                                    reflect(panel.map_or(v, |p| p.at(v)))
                                },
                                trace,
                            )?
                            .ok_or("collapsed prism edge")?,
                    );
                }
                let ring = if mirror { reverse(&ring) } else { ring };
                if !ring.iter().all(|&id| uses.insert(id)) {
                    return Err("repeated prism edge".into());
                }
                loops.push(ring);
            }
            let edge = f.rings[0][0];
            if let Some((_, o, r)) = panel.and_then(|p| p.seat).filter(|&(i, _, _)| i == id) {
                // Split the spherical floor at the meridians of the mouth.
                let center = reflect(o);
                let axis = self.axis(center, Z, X);
                let sphere = self.entity(format!("SPHERICAL_SURFACE('',#{axis},{})", real(r)));
                let mut sides = vec![];
                for e in &rings[0] {
                    let a = reflect(e.a);
                    let arc = graph
                        .edge(
                            self,
                            |t| {
                                let (s, c) = (t * std::f64::consts::FRAC_PI_2).sin_cos();
                                [
                                    center[0] + (a[0] - center[0]) * c,
                                    center[1] + (a[1] - center[1]) * c,
                                    center[2] - s * r,
                                ]
                            },
                            Trace::Arc(center),
                        )?
                        .ok_or("collapsed bowl edge")?;
                    sides.push(arc);
                }
                if mirror {
                    sides.rotate_left(1);
                    sides.reverse();
                }
                for (i, &rim) in loops[0].iter().enumerate() {
                    let ring = vec![rim, sides[(i + 1) % sides.len()], -sides[i]];
                    faces.push(self.face(sphere, &[ring], false));
                }
                continue;
            }
            let (surface, sense) = if let Some(up) = f.cap {
                if let Some(p) = panel.filter(|p| p.follows(edge.a[2])) {
                    (self.deck(p.poles(), edge.a[2], mirror), up)
                } else {
                    (self.plane([0., 0., edge.a[2]], Z, X), up)
                }
            } else if let Some(b) = f.bend.as_deref() {
                self.support(*b)
            } else if edge.angle == 0. {
                let [x, y, _] = unit(sub(edge.b, edge.a));
                (self.plane(reflect(edge.a), reflect([y, -x, 0.]), Z), true)
            } else if edge.center != [0.; 2] {
                let [x, y] = edge.center;
                let axis = self.axis(reflect([x, y, edge.a[2]]), Z, X);
                let radius = (edge.a[0] - x).hypot(edge.a[1] - y);
                (
                    self.entity(format!("CYLINDRICAL_SURFACE('',#{axis},{})", real(radius))),
                    edge.angle > 0.,
                )
            } else {
                let rz = |[x, y, z]: Point| [x.hypot(y), z];
                let a = rz(edge.a);
                let b = rz(f.rings[0][f.upper()].b);
                let (id, _) = self.support(Band { a, b, center: None });
                (id, edge.angle > 0.)
            };
            faces.push(self.face(surface, &loops, sense));
        }
        if let Some(round) = body.rounding {
            for (surface, ring) in self.rounded_faces(round, &mut graph)? {
                if !ring.iter().all(|&id| uses.insert(id)) {
                    return Err("repeated round edge".into());
                }
                faces.push(self.face(surface, &[ring], true));
            }
        }
        if !uses.iter().all(|id| uses.contains(&-id)) {
            return Err("unmatched prism edge".into());
        }
        let shell = self.entity(format!("CLOSED_SHELL('',({}))", refs(&faces)));
        Ok(self.entity(format!("MANIFOLD_SOLID_BREP('{label}',#{shell})")))
    }
}
