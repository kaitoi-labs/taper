//! Join strips on a common support. CAD keeps only the external wires,
//! while polygon sampling retains the columns joining equal angles.
use super::*;
fn common(a: &Face, b: &Face, joint: Edge) -> bool {
    if a.cap.is_some() || b.cap.is_some() {
        return false;
    }
    let x = a.rings[0][0];
    let y = b.rings[0][0];
    let dir = |e: Edge| unit(sub(xy(e.b), xy(e.a)));
    if x.angle == 0. && y.angle == 0. {
        norm(sub(dir(x), dir(y))) < 1e-10
    } else {
        // Two coaxial supports sharing a generator coincide. Keep the
        // conventional two seams for surfaces that span a full turn.
        joint.a[2] != joint.b[2]
            && x.center == y.center
            && (joint.a[1] - x.center[1]).abs() > EPS
            && x.angle * y.angle > 0.
    }
}
pub(super) fn combine(r: &mut Ring, degree: &BTreeMap<Node, usize>) {
    let smooth = |a: Edge, b: Edge| {
        if degree[&key(b.a)] != 2 {
            return false;
        }
        if a.angle != 0. || b.angle != 0. {
            return a.center == b.center && a.angle * b.angle > 0.;
        }
        let direction = |e: Edge| {
            let d: [f64; 3] = std::array::from_fn(|i| e.b[i] - e.a[i]);
            let n = d[0].hypot(d[1]).hypot(d[2]);
            d.map(|x| x / n)
        };
        let (u, v) = (direction(a), direction(b));
        (0..3).all(|i| (u[i] - v[i]).abs() < 1e-10)
    };
    let Some(i) = (0..r.len()).find(|&i| !smooth(r[(i + r.len() - 1) % r.len()], r[i])) else {
        return;
    };
    r.rotate_left(i);
    let mut merged: Ring = vec![];
    for &e in r.iter() {
        if let Some(last) = merged.last_mut().filter(|p| smooth(**p, e)) {
            last.b = e.b;
            last.angle += e.angle;
        } else {
            merged.push(e)
        }
    }
    *r = merged;
}
impl Boundary {
    pub(crate) fn regions(&self) -> Result<Vec<(usize, Vec<Ring>)>> {
        self.grouped(false)
    }
    // Compact meshes can share the CAD plane boundaries, but keep
    // the vertical columns on cylinders to match angular samples.
    pub(super) fn grouped(&self, columns: bool) -> Result<Vec<(usize, Vec<Ring>)>> {
        let mut owners = BTreeMap::new();
        for (i, f) in self.faces.iter().enumerate() {
            for e in f.rings.iter().flatten() {
                owners.insert(e.pair(), i);
            }
        }
        let mut seen = BTreeSet::new();
        let mut result = vec![];
        let mut degree = BTreeMap::new();
        for (id, face) in self.faces.iter().enumerate() {
            if !seen.insert(id) {
                continue;
            }
            let rings = if face.cap.is_some() || (columns && face.rings[0][0].angle != 0.) {
                face.rings.clone()
            } else {
                let mut stack = vec![id];
                let mut edges = vec![];
                while let Some(i) = stack.pop() {
                    let f = &self.faces[i];
                    for &e in &f.rings[0] {
                        let j = owners[&e.rev().pair()];
                        if common(f, &self.faces[j], e) {
                            if seen.insert(j) {
                                stack.push(j);
                            }
                        } else {
                            edges.push(e)
                        }
                    }
                }
                let mut rings = cap::loops(edges)?;
                // Largest absolute area in (distance, height) or (angle,
                // height) is the exterior of this connected wall.
                let edge = face.rings[0][0];
                let axis = unit(sub(xy(edge.b), xy(edge.a)));
                let area = |r: &Ring| {
                    r.iter()
                        .map(|e| {
                            let du = if edge.angle == 0. {
                                dot(axis, sub(xy(e.b), xy(e.a)))
                            } else {
                                e.angle
                            };
                            du * e.a[2]
                        })
                        .sum::<f64>()
                        .abs()
                };
                rings.sort_by(|a, b| area(b).total_cmp(&area(a)));
                rings
            };
            for e in rings.iter().flatten() {
                *degree.entry(key(e.a)).or_default() += 1;
            }
            result.push((id, rings));
        }
        for (_, rings) in &mut result {
            for r in rings {
                combine(r, &degree)
            }
        }
        Ok(result)
    }
}
