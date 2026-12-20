//! Share analytic rim edges and fitted crossing curves with the planar faces.
use super::*;
use crate::turn::prism::compose::drill::{Bore, FaceId, WallRole};
use std::collections::BTreeMap;
type Holes = BTreeMap<FaceId, Vec<Ring>>;
// One oriented half-turn can cross several planes and straight steps.
#[derive(Default)]
pub(super) struct Station {
    halves: [Ring; 2],
    seam: [[Point; 2]; 2],
}
impl Station {
    fn simple(pair: &[Id], at: impl Fn(f64) -> Point) -> Self {
        Self {
            halves: [vec![pair[0]], vec![pair[1]]],
            seam: [[at(0.), at(PI)]; 2],
        }
    }
}

impl Writer {
    pub(super) fn drill_faces(
        &mut self,
        bores: &[Bore],
        mirror: bool,
        graph: &mut Graph,
        faces: &mut Vec<Id>,
        mut openings: Vec<[Station; 2]>,
    ) -> Result<Holes> {
        let flip = |[x, y, z]: Point| [x, if mirror { -y } else { y }, z];
        let orient = |r: Ring| if mirror { reverse(&r) } else { r };
        let mut ports = Holes::new();
        let mut windows = Holes::new();
        let mut gaps = BTreeMap::new();
        // Smaller branches precede the containing bore. The two sides
        // consume the same trim with opposite orientations.
        for (i, b) in bores.iter().enumerate().rev() {
            let [u, _, n] = b.frame.axes.map(flip);
            let axis = self.axis(flip(b.frame.origin), n, u);
            let surface = self.entity(format!("CYLINDRICAL_SURFACE('',#{axis},{})", real(b.r)));
            // Each station is a closed wire of two half-turns.
            let outside = b.role == WallRole::Stock;
            let passage = b.role == WallRole::Passage;
            let mut stations = vec![];
            if let Some(pair) = openings.pop() {
                stations.extend(pair)
            } else if !passage {
                for k in 0..2 {
                    let mut pair = vec![];
                    let center = flip(b.center(k));
                    let normal = flip(b.ends[k].normal);
                    let slope = dot(n, normal);
                    let major = sub(n, normal.map(|v| slope * v));
                    for half in 0..2 {
                        let trace = if dot(major, major) < 1e-20 {
                            Trace::Arc(center)
                        } else {
                            Trace::Ellipse(center, unit(major), b.r / slope.abs(), b.r)
                        };
                        let e = graph
                            .edge(self, |t| flip(b.rim(k, PI * (half as f64 + t))), trace)?
                            .ok_or("collapsed opening")?;
                        pair.push(e);
                    }
                    let ring = orient(if (k == 0) != outside {
                        pair.clone()
                    } else {
                        reverse(&pair)
                    });
                    if let Some(id) = b.ends[k].face {
                        ports.entry(id).or_default().push(ring)
                    } else {
                        let plane = self.plane(center, n, u);
                        faces.push(self.face(plane, &[ring], (k == 0) != outside))
                    }
                    stations.push(Station::simple(&pair, |angle| flip(b.rim(k, angle))));
                }
            }
            if let Some(j) = b.trunk.filter(|_| b.notch.is_none()) {
                let main = &bores[j];
                for k in 0..2 {
                    let mut pair = vec![];
                    // Each arc spans the retained angle from the exposed
                    // generator to the far pole, or back to the other lip.
                    let at = |half: usize, t: f64| {
                        let start = if half == 0 { b.clip } else { PI };
                        flip(b.joint(
                            main,
                            k,
                            if b.clip == 0. {
                                PI * (half as f64 + t)
                            } else {
                                start + (PI - b.clip) * t
                            },
                        ))
                    };
                    for half in 0..2 {
                        pair.push(
                            graph
                                .edge(self, |t| at(half, t), Trace::Smooth)?
                                .ok_or("collapsed crossing")?,
                        );
                    }
                    let side = usize::from((k == 0) == (dot(b.axis(), main.frame.axes[1]) > 0.));
                    let mut station = Station::simple(&pair, |angle| flip(b.joint(main, k, angle)));
                    if b.clip > 0. {
                        station.seam[0][0] = at(0, 0.);
                        station.seam[1][0] = at(1, 1.);
                        let link = if k == 0 { reverse(&pair) } else { pair };
                        gaps.insert(
                            (j, side),
                            (link, station.seam[1 - k][0], station.seam[k][0]),
                        );
                    } else {
                        windows
                            .entry((j, side))
                            .or_default()
                            .push(orient(if k == 0 { reverse(&pair) } else { pair }));
                    }
                    stations.insert(k + usize::from(!passage), station);
                }
            }
            for wires in stations.as_chunks::<2>().0 {
                for half in 0..2 {
                    let mut boundary = vec![];
                    for (k, wire) in wires.iter().enumerate() {
                        let side = half ^ k;
                        if k == 0 {
                            boundary.extend(reverse(&wire.halves[half]))
                        } else {
                            boundary.extend(&wire.halves[half])
                        }
                        let from = wire.seam[half][side];
                        let to = wires[1 - k].seam[half][side];
                        let line = |w: &mut Writer,
                                    g: &mut Graph,
                                    a: Point,
                                    b: Point|
                         -> Result<Id> {
                            let d = sub(b, a);
                            g.edge(w, |t| std::array::from_fn(|i| a[i] + t * d[i]), Trace::Line)?
                                .ok_or_else(|| "collapsed drill seam".into())
                        };
                        if b.clip > 0. && side == 0 && b.trunk.is_none() {
                            let (link, p, q) =
                                gaps.remove(&(i, half)).ok_or("missing open crossing")?;
                            boundary.push(line(self, graph, from, p)?);
                            boundary.extend(link);
                            boundary.push(line(self, graph, q, to)?);
                        } else if let Some(o) =
                            b.notch.filter(|_| side == usize::from(b.trunk.is_some()))
                        {
                            let at = |end, t| flip(b.saddle(&bores[o], half, end, t));
                            boundary.push(line(self, graph, from, at(k, 0.))?);
                            for end in [k, 1 - k] {
                                let edge = graph
                                    .edge(self, |t| at(end, t), Trace::Smooth)?
                                    .ok_or("collapsed saddle")?;
                                boundary.push(if end == k { edge } else { -edge })
                            }
                            boundary.push(line(self, graph, at(1 - k, 0.), to)?);
                        } else {
                            boundary.push(line(self, graph, from, to)?);
                        }
                    }
                    let mut loops = vec![orient(boundary)];
                    loops.extend(windows.remove(&(i, half)).unwrap_or_default());
                    if outside {
                        for wire in &mut loops {
                            *wire = reverse(wire);
                        }
                    }
                    faces.push(self.face(surface, &loops, outside));
                }
            }
        }
        if !windows.is_empty() || !gaps.is_empty() {
            return Err("unpaired drill trim".into());
        }
        Ok(ports)
    }
}
impl Writer {
    pub(super) fn exits(
        &mut self,
        cuts: &crate::turn::prism::compose::drill::exit::Exit,
        bores: &[Bore],
        mirror: bool,
        graph: &mut Graph,
        faces: &mut Vec<Id>,
    ) -> Result<Vec<[Station; 2]>> {
        use crate::turn::prism::compose::drill::exit::Segment;
        let flip = |[x, y, z]: Point| [x, if mirror { -y } else { y }, z];
        let orient = |r: Ring| if mirror { reverse(&r) } else { r };
        let line = |w: &mut Writer, g: &mut Graph, a: Point, b: Point| {
            g.edge(
                w,
                |t| flip(std::array::from_fn(|i| a[i] + t * (b[i] - a[i]))),
                Trace::Line,
            )?
            .ok_or_else(|| String::from("collapsed seam"))
        };
        let mut rims = Vec::new();
        let mut uses = std::collections::BTreeSet::new();
        let mut openings = Vec::new();
        let mut current = bores.iter().peekable();
        for (i, wall) in cuts.walls.iter().enumerate() {
            let active = current.peek().copied();
            if active.is_some_and(|b| b.sectors.start == i) {
                openings.push(<[Station; 2]>::default());
            }
            let [u, _, n] = wall.frame.axes.map(flip);
            let surface = active.is_none().then(|| {
                let axis = self.axis(flip(wall.frame.origin), n, u);
                self.entity(format!(
                    "CYLINDRICAL_SURFACE('',#{axis},{})",
                    real(wall.radius)
                ))
            });
            let mut edges = [0; 2];
            let mut wire = vec![];
            for (k, e) in edges.iter_mut().enumerate() {
                let normal = flip(wall.normal[k]);
                let slope = dot(n, normal);
                let major = sub(n, normal.map(|v| v * slope));
                let center = flip(wall.center[k]);
                let trace = if dot(major, major) < 1e-20 {
                    Trace::Arc(center)
                } else {
                    Trace::Ellipse(center, unit(major), wall.radius / slope.abs(), wall.radius)
                };
                *e = graph
                    .edge(self, |t| flip(wall.edge(k, t)), trace)?
                    .ok_or("collapsed rim")?;
                if let Some(b) = active {
                    let half = usize::from(wall.range[0] >= PI);
                    let station = &mut openings.last_mut().unwrap()[k];
                    let chain = &mut station.halves[half];
                    let [mut start, mut end] =
                        [0, 1].map(|side| wall.chain(side, k, b.ends[0].z).to_vec());
                    if k == 0 {
                        start.reverse()
                    } else {
                        end.reverse()
                    }
                    if chain.is_empty() {
                        station.seam[half][half] = flip(start[0])
                    }
                    station.seam[half][1 - half] = flip(*end.last().unwrap());
                    let mut append = |id: Id| -> Result<()> {
                        if !uses.insert(if k == 0 { -id } else { id }) {
                            return Err("repeated crossing edge".into());
                        }
                        chain.push(id);
                        Ok(())
                    };
                    for p in start.windows(2) {
                        append(line(self, graph, p[0], p[1])?)?
                    }
                    append(if k == 0 { *e } else { -*e })?;
                    for p in end.windows(2) {
                        append(line(self, graph, p[0], p[1])?)?
                    }
                    continue;
                }
                wire.push(-*e);
                let chain = wall.ends[k]
                    .windows(2)
                    .map(|pair| line(self, graph, pair[0], pair[1]))
                    .collect::<Result<Vec<_>>>()?;
                wire.extend(if k == 0 { chain } else { reverse(&chain) });
            }
            rims.push(edges);
            if !wire.iter().all(|id| uses.insert(*id)) {
                return Err("repeated drill edge".into());
            }
            if let Some(surface) = surface {
                faces.push(self.face(surface, &[orient(wire)], false));
            }
            if active.is_some_and(|b| b.sectors.end == i + 1) {
                current.next();
            }
        }
        for (i, b) in bores.iter().enumerate().filter(|(_, b)| b.clip > 0.) {
            for (side, id) in [b.sectors.start, b.sectors.end - 1].into_iter().enumerate() {
                let wall = &cuts.walls[id];
                for (k, p) in b.lip(&bores[1 - i], side).into_iter().enumerate() {
                    let chain = wall.chain(side, k, b.ends[0].z);
                    let q = if k == 0 {
                        *chain.last().unwrap()
                    } else {
                        chain[0]
                    };
                    let id = line(self, graph, q, p)?;
                    if !uses.insert(if k == side { id } else { -id }) {
                        return Err("repeated open seam".into());
                    }
                }
            }
        }
        for (f, wires) in &cuts.planes {
            let mut loops = vec![];
            for wire in wires {
                let mut ring = vec![];
                for &e in wire {
                    let id = match e {
                        Segment::Line(a, b) => line(self, graph, a, b)?,
                        Segment::Rim(i, k) => rims[i][k],
                    };
                    if !uses.insert(id) {
                        return Err("repeated plane edge".into());
                    }
                    ring.push(id)
                }
                loops.push(orient(ring));
            }
            let plane = self.plane(flip(f.origin), flip(f.axes[2]), flip(f.axes[0]));
            faces.push(self.face(plane, &loops, true))
        }
        if !uses.iter().all(|e| uses.contains(&-e)) {
            return Err("unpaired drill seam".into());
        }
        Ok(openings)
    }
}
