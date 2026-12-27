//! Optional planar strip around an aperture. Use the existing outline
//! exactly, including the sampled chords of a curved tool.
use super::*;

fn pairs(ids: &[u32]) -> impl Iterator<Item = (u32, u32)> + '_ {
    ids.iter().copied().zip(ids.iter().copied().cycle().skip(1))
}
fn offset(m: &Mesh, rings: &[Vec<u32>], index: usize) -> Option<Vec<Point>> {
    let hole = &rings[index];
    let n = hole.len();
    if n < 8 {
        return None;
    }
    let p = |i: u32| xy(m.vertices[i as usize]);
    let convex = (0..n).all(|k| side(p(hole[k]), p(hole[(k + 1) % n]), p(hole[(k + 2) % n])) <= 0.);
    // Limit the strip by both directions of point-to-segment clearance.
    // Include nonincident edges of the aperture itself for reentrant corners.
    let mut w = f64::INFINITY;
    let mut longest = 0.0_f64;
    let gap = |r: &[u32], s: &[u32]| {
        let mut d = f64::INFINITY;
        for (a, b) in pairs(r) {
            let v = sub(p(b), p(a));
            for &c in s {
                if c == a || c == b {
                    continue;
                }
                let u = sub(p(c), p(a));
                let t = (dot(u, v) / dot(v, v)).clamp(0., 1.);
                d = d.min(norm(sub(u, v.map(|x| x * t))));
            }
        }
        d
    };
    for (a, b) in pairs(hole) {
        let edge = norm(sub(p(b), p(a)));
        w = w.min(edge);
        longest = longest.max(edge);
    }
    for (i, r) in rings.iter().enumerate() {
        if i != index {
            w = w.min(0.45 * gap(r, hole).min(gap(hole, r)))
        } else if !convex {
            w = w.min(0.45 * gap(r, hole))
        }
    }
    if w < longest * 0.06 || w < 1e-5 {
        return None;
    }
    let out: Vec<_> = (0..n)
        .map(|i| {
            let [a, b, c] = [(i + n - 1) % n, i, (i + 1) % n].map(|j| p(hole[j]));
            let [x, y] = unit(sub(unit(sub(b, a)), unit(sub(b, c))));
            [b[0] - w * y, b[1] + w * x, m.vertices[hole[i] as usize][2]]
        })
        .collect();
    // Check both diagonals before exposing a quad to other readers.
    for i in 0..n {
        let j = (i + 1) % n;
        let mut q = [p(hole[i]), p(hole[j]), xy(out[j]), xy(out[i])];
        for _ in 0..4 {
            if !stable([q[0], q[1], q[2]]) {
                return None;
            }
            q.rotate_left(1);
        }
    }
    Some(out)
}
pub(super) fn add(m: &mut Mesh, rings: &[Vec<u32>], up: bool, support: bool) -> bool {
    if rings.iter().map(Vec::len).sum::<usize>() > MAX_CAP_VERTICES {
        return false;
    }
    let (start, base) = (m.vertices.len(), m.faces.len());
    let mut grown = rings.to_vec();
    for (i, r) in grown.iter_mut().enumerate().skip(1) {
        let Some(points) = offset(m, rings, i) else {
            continue;
        };
        let j = m.vertices.len() as u32;
        m.vertices.extend(points);
        for (k, t) in r.iter_mut().enumerate() {
            *t = j + k as u32
        }
        for ((a, b), (x, y)) in pairs(&rings[i]).zip(pairs(r)) {
            let [a, b, c, d] = if up { [a, b, y, x] } else { [a, x, y, b] };
            m.faces.extend([[a, b, c], [a, c, d]]);
        }
    }
    let cap = m.faces.len();
    if cap == base {
        return false;
    }
    if triangulate(m, grown, up, [0, 1]).is_err() {
        m.faces.truncate(base);
        m.vertices.truncate(start);
        return false;
    }
    finish_cap(m, cap, up, support);
    true
}
