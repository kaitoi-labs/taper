//! A fitted insert can inherit the sampled surface underneath it. Clip
//! each support triangle against its silhouette and carry the height
//! through the clip, so both surfaces agree even between vertices.
use super::*;
use crate::mesh::{Mesh, MAX_TRIANGLES};

fn boundary(rim: &mut BTreeSet<(u32, u32)>, t: [u32; 3]) {
    for i in 0..3 {
        let (a, b) = (t[i], t[(i + 1) % 3]);
        if !rim.remove(&(b, a)) {
            rim.insert((a, b));
        }
    }
}
fn clip(poly: &mut Vec<Point>, tmp: &mut Vec<Point>, a: V, b: V) {
    let side = |p| cross(sub(b, a), sub(xy(p), a));
    let mut prev = *poly.last().unwrap();
    for &v in poly.iter() {
        let (from, to) = (side(prev), side(v));
        if (from < 0.) != (to < 0.) {
            let t = from / (from - to);
            tmp.push(std::array::from_fn(|k| prev[k] + t * (v[k] - prev[k])));
        }
        if to >= 0. {
            tmp.push(v)
        }
        prev = v;
    }
    std::mem::swap(poly, tmp);
    tmp.clear();
}
// Remove collinear subdivision points before clipping. A convex rim
// needs one pass. Partition a concave rim with the existing cap solver
// so interior diagonals of the old insert never imprint on the new one.
fn masks(original: &Mesh, rim: &BTreeSet<(u32, u32)>) -> Option<Vec<Vec<(V, V)>>> {
    let next: BTreeMap<_, _> = rim.iter().copied().collect();
    if next.len() != rim.len() {
        return None;
    }
    let start = rim.first()?.0;
    let mut a = start;
    let mut profile = Mesh::default();
    let mut convex = true;
    let mut corners = 0;
    for _ in 0..rim.len() {
        let b = *next.get(&a)?;
        let c = *next.get(&b)?;
        corners += 1;
        let [u, v, w] = [a, b, c].map(|i| xy(original.vertices[i as usize]));
        let turn = cross(sub(v, u), sub(w, v));
        if turn.abs() > 1e-12 {
            convex &= turn > 0.;
            profile.vertices.push(original.vertices[b as usize]);
        }
        a = b;
        if a == start {
            break;
        }
    }
    if a == start && corners < rim.len() {
        return pierced(original, next);
    }
    let n = profile.vertices.len();
    if n < 3 || a != start || next.len() != rim.len() {
        return None;
    }
    if convex {
        return Some(vec![(0..n)
            .map(|i| (xy(profile.vertices[i]), xy(profile.vertices[(i + 1) % n])))
            .collect()]);
    }
    cap::triangulate(&mut profile, vec![(0..n as u32).collect()], true, [0, 1]).ok()?;
    Some(sides(&profile))
}
fn sides(profile: &Mesh) -> Vec<Vec<(V, V)>> {
    let triangle = |t: &[u32; 3]| {
        let [a, b, c] = t.map(|i| xy(profile.vertices[i as usize]));
        vec![(a, b), (b, c), (c, a)]
    };
    profile.faces.iter().map(triangle).collect()
}
// An outline with counters, such as most printed letters.
fn pierced(original: &Mesh, mut next: BTreeMap<u32, u32>) -> Option<Vec<Vec<(V, V)>>> {
    let mut profile = Mesh::default();
    let mut rings = vec![];
    while let Some((&start, _)) = next.first_key_value() {
        let mut path = vec![];
        let mut a = start;
        while let Some(b) = next.remove(&a) {
            path.push(original.vertices[a as usize]);
            a = b;
        }
        if a != start {
            return None;
        }
        let n = path.len();
        let (mut ring, mut area) = (vec![], 0.);
        for i in 0..n {
            let [u, v, w] = [path[(i + n - 1) % n], path[i], path[(i + 1) % n]].map(xy);
            area += cross(v, w) / 2.;
            if cross(sub(v, u), sub(w, v)).abs() > 1e-12 {
                ring.push(profile.vertices.len() as u32);
                profile.vertices.push(path[i]);
            }
        }
        rings.push((area, ring));
    }
    // One outline runs counterclockwise, and its counters the other way.
    rings.sort_by(|a, b| b.0.total_cmp(&a.0));
    if rings[0].0 <= 0. || rings[1..].iter().any(|r| r.0 >= 0.) {
        return None;
    }
    let rings = rings.into_iter().map(|r| r.1).collect();
    cap::triangulate(&mut profile, rings, true, [0, 1]).ok()?;
    Some(sides(&profile))
}
/// Finest detail kept where print is cut from its support, in millimetres.
const FINE: f64 = 5e-4;
// Cutting can leave a needle or a flat triangle too thin for single
// precision. Weld points closer than FINE, then turn the long edge of each
// flat triangle. Both keep the surface well within a micrometre.
fn thicken(cut: &Mesh, drop: f64) -> Option<Mesh> {
    let mut cells = BTreeMap::<[i64; 2], Vec<u32>>::new();
    let mut points: Vec<Point> = vec![];
    let mut weld = |p: Point| {
        let cell = xy(p).map(|v| (v / FINE).floor() as i64);
        for i in -1..=1 {
            for j in -1..=1 {
                let near = cells.get(&[cell[0] + i, cell[1] + j]);
                for &k in near.into_iter().flatten() {
                    if norm(sub(xy(points[k as usize]), xy(p))) < FINE {
                        return k;
                    }
                }
            }
        }
        let k = points.len() as u32;
        cells.entry(cell).or_default().push(k);
        points.push(p);
        k
    };
    // Top faces use the even points, each above its copy on the support.
    let mut faces: Vec<_> = cut
        .faces
        .iter()
        .filter(|t| t.iter().all(|i| i % 2 == 0))
        .map(|t| t.map(|i| weld(cut.vertices[i as usize])))
        .filter(|[a, b, c]| a != b && b != c && c != a)
        .collect();
    let at = |i: u32| xy(points[i as usize]);
    // The longest edge first, with the height of the triangle on it.
    let longest = |t: [u32; 3]| {
        let turns = [t, [t[1], t[2], t[0]], [t[2], t[0], t[1]]];
        let size = |t: &[u32; 3]| norm(sub(at(t[1]), at(t[0])));
        let t = turns.into_iter().max_by(|a, b| size(a).total_cmp(&size(b)));
        let [a, b, c] = t.unwrap();
        let area = cross(sub(at(b), at(a)), sub(at(c), at(a)));
        ([a, b, c], area / size(&[a, b, c]))
    };
    let mut owners = BTreeMap::new();
    for (i, t) in faces.iter().enumerate() {
        for k in 0..3 {
            if owners.insert((t[k], t[(k + 1) % 3]), i).is_some() {
                return None;
            }
        }
    }
    let mut dead = vec![false; faces.len()];
    let mut work: Vec<usize> = (0..faces.len()).collect();
    let mut steps = 8 * faces.len();
    while let Some(i) = work.pop() {
        let ([a, b, c], height) = longest(faces[i]);
        if dead[i] || height > FINE / 4. {
            continue;
        }
        steps = steps.checked_sub(1)?;
        for edge in [(a, b), (b, c), (c, a)] {
            owners.remove(&edge);
        }
        let Some(j) = owners.remove(&(b, a)) else {
            // On the outline. The two shorter edges take its place.
            dead[i] = true;
            continue;
        };
        let d = faces[j].into_iter().find(|v| ![a, b].contains(v))?;
        for edge in [(a, d), (d, b)] {
            owners.remove(&edge);
        }
        for (k, t) in [(i, [c, a, d]), (j, [d, b, c])] {
            faces[k] = t;
            work.push(k);
            for e in 0..3 {
                if owners.insert((t[e], t[(e + 1) % 3]), k).is_some() {
                    return None;
                }
            }
        }
    }
    let mut mesh = Mesh::default();
    for mut p in points {
        mesh.vertices.push(p);
        p[2] -= drop;
        mesh.vertices.push(p);
    }
    let mut rim = BTreeSet::new();
    for (_, t) in dead.iter().zip(faces).filter(|(dead, _)| !**dead) {
        boundary(&mut rim, t);
        let [a, b, c] = t.map(|i| 2 * i);
        mesh.faces.extend([[a, b, c], [a + 1, c + 1, b + 1]]);
    }
    for (a, b) in rim {
        let [a, b] = [2 * a, 2 * b];
        mesh.faces.extend([[b, a, a + 1], [b, a + 1, b + 1]]);
    }
    // Welding can leave a point that no face uses.
    let mut ids = BTreeMap::new();
    let mut vertices = vec![];
    for i in mesh.faces.iter_mut().flatten() {
        *i = *ids.entry(*i).or_insert_with(|| {
            vertices.push(mesh.vertices[*i as usize]);
            vertices.len() as u32 - 1
        });
    }
    mesh.vertices = vertices;
    Some(mesh)
}
impl Panel {
    /// `plain` inserts keep every cut point, as they always did.
    pub(crate) fn conform(
        &self,
        original: &Mesh,
        (base, level, corner): (&Mesh, f64, Point),
        plain: bool,
        budget: &mut usize,
    ) -> Option<Mesh> {
        let (lo, hi) = self.stock.boundary.z_range();
        if !self.follows(lo) {
            return None;
        }
        // The support has its own origin on the shared grid.
        let shift = sub(xy(self.grid[0][0]), xy(corner));
        let area = |[a, b, c]: [Point; 3]| cross(sub(xy(b), xy(a)), sub(xy(c), xy(a)));
        let mut rim = BTreeSet::new();
        let mut footprint = 0.;
        for &t in &original.faces {
            let p = t.map(|i| original.vertices[i as usize]);
            let a = area(p);
            // A split wall along a slanted edge can round to a sliver.
            let [u, v] = [p[1], p[2]].map(|q| -> Point { std::array::from_fn(|k| q[k] - p[0][k]) });
            let whole = crate::mesh::cross(u, v).iter().map(|x| x * x).sum::<f64>();
            if a > 0. && a * a > 1e-12 * whole {
                footprint += a * 0.5;
                boundary(&mut rim, t)
            }
        }
        let masks = masks(original, &rim)?;
        *budget = budget.checked_sub(base.faces.len())?;
        let support = base.faces.iter().filter_map(|face| {
            let mut tri = face.map(|i| base.vertices[i as usize]);
            if shift != [0.; 2] {
                for p in &mut tri {
                    p[0] += shift[0];
                    p[1] += shift[1];
                }
            }
            if area(tri) <= 0.
                || tri
                    .iter()
                    .any(|&p| (p[2] - self.value(xy(p), false) - level).abs() > EPS)
            {
                return None;
            }
            Some(tri)
        });
        let mut mesh = imprint(
            &masks,
            support,
            |p| {
                let top = p[2] + (hi - level);
                [top, top - (hi - lo)]
            },
            budget,
        )?;
        let mut slack = 1e-9;
        if !plain {
            mesh = thicken(&mesh, hi - lo)?;
            slack = 1e-3;
        }
        // Convex clipping is admissible only for complete support. Reject
        // partial cover and holes rather than fill them.
        // The source top and bottom may use different diagonals. Only
        // the new matched triangles have exactly constant thickness.
        let volume = mesh.volume();
        if mesh.faces.is_empty()
            || mesh.faces.len() > MAX_TRIANGLES
            || (volume / ((hi - lo) * footprint) - 1.).abs() > slack
            || (volume / self.volume - 1.).abs() > 0.0049
        {
            return None;
        }
        mesh.validate().ok()?;
        Some(mesh)
    }
}

/// Clip positive-facing support triangles in their mounting plane.
/// Only the two heights differ between surface print and a flat mount.
pub(crate) fn imprint(
    masks: &[Vec<(V, V)>],
    support: impl Iterator<Item = [Point; 3]>,
    levels: impl Fn(Point) -> [f64; 2],
    budget: &mut usize,
) -> Option<Mesh> {
    let bounds = |points: &mut dyn Iterator<Item = V>| {
        let start = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        points.fold(start, |(lo, hi), p| {
            let pick = |f: fn(f64, f64) -> f64, a: V| [f(a[0], p[0]), f(a[1], p[1])];
            (pick(f64::min, lo), pick(f64::max, hi))
        })
    };
    let apart = |a: (V, V), b: (V, V)| (0..2).any(|k| a.1[k] < b.0[k] || a.0[k] > b.1[k]);
    let boxes: Vec<_> = masks
        .iter()
        .map(|m| bounds(&mut m.iter().map(|e| e.0)))
        .collect();
    let mut rim = BTreeSet::new();
    let mut mesh = Mesh::default();
    let mut ids = BTreeMap::new();
    let mut poly = vec![];
    let mut tmp = vec![];
    let area = |[a, b, c]: [Point; 3]| cross(sub(xy(b), xy(a)), sub(xy(c), xy(a)));
    for tri in support {
        if area(tri) <= 0. {
            continue;
        }
        let near = bounds(&mut tri.iter().map(|&p| xy(p)));
        for (edges, limits) in masks.iter().zip(&boxes) {
            if apart(near, *limits) {
                continue;
            }
            *budget = budget.checked_sub(edges.len())?;
            poly.clear();
            poly.extend(tri);
            for &(a, b) in edges {
                clip(&mut poly, &mut tmp, a, b);
                if poly.len() < 3 {
                    break;
                }
            }
            let mut index = |mut p: Point| {
                let [top, bottom] = levels(p);
                p[2] = top;
                *ids.entry(key(p)).or_insert_with(|| {
                    let i = mesh.vertices.len() as u32;
                    mesh.vertices.push(p);
                    p[2] = bottom;
                    mesh.vertices.push(p);
                    i
                })
            };
            let first = mesh.faces.len();
            for i in 2..poly.len() {
                let t = [poly[0], poly[i - 1], poly[i]];
                if area(t) <= 0. {
                    continue;
                }
                let [a, b, c] = t.map(&mut index);
                if a == b || a == c || b == c {
                    continue;
                }
                mesh.faces.push([a, b, c]);
            }
            // Only flip diagonals inside one plane of the support.
            if mesh.faces.len() > first + 1 {
                cap::improve(
                    &mut mesh.faces[first..],
                    |i| xy(mesh.vertices[i as usize]),
                    true,
                );
            }
            for i in first..mesh.faces.len() {
                let [a, b, c] = mesh.faces[i];
                mesh.faces.push([a + 1, c + 1, b + 1]);
                boundary(&mut rim, [a, b, c]);
            }
            if mesh.faces.len() > MAX_TRIANGLES {
                return None;
            }
        }
    }
    for (a, b) in rim {
        mesh.faces.extend([[b, a, a + 1], [b, a + 1, b + 1]]);
    }
    Some(mesh)
}
