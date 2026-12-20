//! Interior sampling and face ordering on trimmed height fields.
use super::*;

// Seed a regular interior in the error metric. Insert only inside an
// existing triangle, so holes, cap walls and their samples stay fixed.
// The usual refinement below still checks every resulting triangle.
pub(super) fn lattice(mesh: &mut Mesh, scale: V, panel: &Panel) {
    let unit = scale.map(|s| s * std::f64::consts::SQRT_2);
    if unit[0].min(unit[1]) <= 0.0
        || mesh
            .vertices
            .iter()
            .any(|&[x, y, _]| (x * unit[0]).abs().max((y * unit[1]).abs()) > 1e12)
    {
        return;
    }
    let chart = |[x, y, _]: Point| [x * unit[0], y * unit[1]];
    let mut rim = std::collections::BTreeSet::new();
    let mut protect = |v: Point| {
        let [u, t] = chart(v);
        let a = u.floor() as i64;
        let b = t.floor() as i64;
        for x in a..=a + 1 {
            for y in b..=b + 1 {
                if (u - x as f64).hypot(t - y as f64) < 0.59 {
                    rim.insert((v[2].to_bits(), [x, y]));
                }
            }
        }
    };
    for &v in &mesh.vertices {
        protect(v)
    }
    for &ids in &mesh.faces {
        let p = ids.map(|i| mesh.vertices[i as usize]);
        for i in 0..3 {
            let [a, b, c] = [p[i], p[(i + 1) % 3], p[(i + 2) % 3]];
            if a[2] == b[2] && a[2] != c[2] {
                protect(mix(a, b, 0.5))
            }
        }
    }
    let mut budget = MAX_TRIANGLES * 6;
    for idx in 0..mesh.faces.len() {
        let [a, b, c] = mesh.faces[idx].map(|i| mesh.vertices[i as usize]);
        if a[2] != b[2] || a[2] != c[2] || !panel.follows(a[2]) {
            continue;
        }
        let p = [a, b, c].map(chart);
        let up = cross(sub(p[1], p[0]), sub(p[2], p[0])) > 0.;
        let bounds = |i: usize| {
            let s = p.map(|q| q[i]);
            s.into_iter().reduce(f64::min).unwrap().ceil() as i64
                ..=s.into_iter().reduce(f64::max).unwrap().floor() as i64
        };
        let (xs, ys) = (bounds(0), bounds(1));
        let cost = xs.size_hint().0.saturating_mul(ys.size_hint().0);
        if cost == 0 {
            continue;
        }
        if cost > budget {
            return;
        }
        budget -= cost;
        let mut todo = vec![idx];
        for y in ys {
            for x in xs.clone() {
                if rim.contains(&(a[2].to_bits(), [x, y])) {
                    continue;
                }
                let v = [x as f64 / unit[0], y as f64 / unit[1], a[2]];
                if budget < todo.len() || mesh.faces.len() + 2 > MAX_TRIANGLES {
                    return;
                }
                budget -= todo.len();
                if let Some(&i) = todo.iter().rev().find(|&&i| {
                    let [a, b, c] = mesh.faces[i].map(|j| xy(mesh.vertices[j as usize]));
                    [(a, b), (b, c), (c, a)].iter().all(|&(a, b)| {
                        let t = if up { [a, b, xy(v)] } else { [b, a, xy(v)] };
                        cross(sub(t[1], t[0]), sub(t[2], t[0])) > 1e-10 && cap::stable(t)
                    })
                }) {
                    let [r, s, t] = mesh.faces[i];
                    let id = mesh.vertices.len() as u32;
                    mesh.vertices.push(v);
                    mesh.faces[i] = [r, s, id];
                    todo.extend([mesh.faces.len(), mesh.faces.len() + 1]);
                    mesh.faces.extend([[s, t, id], [t, r, id]]);
                }
            }
        }
    }
}

// Pair only whole chart rectangles. Their two diagonals have the
// same diameter in the error metric, so either split meets the bound.
// Give all complete cells the same diagonal in triangle deliveries.
pub(super) fn rows(m: &mut Mesh) {
    let diagonal = |[a, b, c]: [u32; 3]| {
        for (i, j, k) in [(a, b, c), (b, c, a), (c, a, b)] {
            let [p, q, r] = [i, j, k].map(|n| m.vertices[n as usize]);
            if p[2] == q[2]
                && q[2] == r[2]
                && p[0] != r[0]
                && p[1] != r[1]
                && ((p[0] == q[0] && q[1] == r[1]) || (p[1] == q[1] && q[0] == r[0]))
            {
                return Some((pair(i, k), [i, j, k]));
            }
        }
        None
    };
    let mut cells = BTreeMap::<_, [u32; 3]>::new();
    let mut pairs = vec![];
    m.faces.retain(|&f| {
        let Some((key, t)) = diagonal(f) else {
            return true;
        };
        if let Some([a, b, c]) = cells.remove(&key) {
            let d = t[1];
            let p = m.vertices[a as usize];
            let q = m.vertices[c as usize];
            if (p[0] < q[0]) == (p[1] < q[1]) {
                pairs.extend([[a, b, c], [a, c, d]]);
            } else {
                pairs.extend([[b, c, d], [b, d, a]]);
            }
        } else {
            cells.insert(key, t);
        }
        false
    });
    m.faces.extend(cells.into_values());
    m.faces.extend(pairs);
}
