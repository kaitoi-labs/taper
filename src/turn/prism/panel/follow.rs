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
    let start = rim.first()?.0;
    let mut a = start;
    let mut profile = Mesh::default();
    let mut convex = true;
    for _ in 0..rim.len() {
        let b = *next.get(&a)?;
        let c = *next.get(&b)?;
        let [u, v, w] = [a, b, c].map(|i| xy(original.vertices[i as usize]));
        let turn = cross(sub(v, u), sub(w, v));
        if turn.abs() > 1e-12 {
            convex &= turn > 0.;
            profile.vertices.push(original.vertices[b as usize]);
        }
        a = b;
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
    Some(
        profile
            .faces
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| xy(profile.vertices[i as usize]));
                vec![(a, b), (b, c), (c, a)]
            })
            .collect(),
    )
}
impl Panel {
    pub(crate) fn conform(
        &self,
        original: &Mesh,
        base: &Mesh,
        level: f64,
        budget: &mut usize,
    ) -> Option<Mesh> {
        let (lo, hi) = self.stock.boundary.z_range();
        if !self.stock.prisms().is_empty() || !self.follows(lo) {
            return None;
        }
        let area = |[a, b, c]: [Point; 3]| cross(sub(xy(b), xy(a)), sub(xy(c), xy(a)));
        let mut rim = BTreeSet::new();
        let mut footprint = 0.;
        for &t in &original.faces {
            let a = area(t.map(|i| original.vertices[i as usize]));
            if a > 0. {
                footprint += a * 0.5;
                boundary(&mut rim, t)
            }
        }
        let masks = masks(original, &rim)?;
        let steps = masks.iter().map(Vec::len).sum::<usize>();
        *budget = budget.checked_sub(steps.checked_mul(base.faces.len())?)?;
        rim.clear();
        let mut mesh = Mesh::default();
        let mut ids = BTreeMap::new();
        let mut poly = vec![];
        let mut tmp = vec![];
        for face in &base.faces {
            let tri = face.map(|i| base.vertices[i as usize]);
            if area(tri) <= 0.
                || tri
                    .iter()
                    .any(|&p| (p[2] - self.value(xy(p), false) - level).abs() > EPS)
            {
                continue;
            }
            for edges in &masks {
                poly.clear();
                poly.extend(tri);
                for &(a, b) in edges {
                    clip(&mut poly, &mut tmp, a, b);
                    if poly.len() < 3 {
                        break;
                    }
                }
                let mut index = |mut p: Point| {
                    p[2] += hi - level;
                    *ids.entry(key(p)).or_insert_with(|| {
                        let i = mesh.vertices.len() as u32;
                        mesh.vertices.push(p);
                        p[2] -= hi - lo;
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
        // Convex clipping is admissible only for complete support. Reject
        // partial cover and holes rather than fill them.
        // The source top and bottom may use different diagonals. Only
        // the new matched triangles have exactly constant thickness.
        let volume = mesh.volume();
        if mesh.faces.is_empty()
            || mesh.faces.len() > MAX_TRIANGLES
            || (volume / ((hi - lo) * footprint) - 1.).abs() > 1e-9
            || (volume / self.volume - 1.).abs() > 0.0049
        {
            return None;
        }
        mesh.validate().ok()?;
        Some(mesh)
    }
}
