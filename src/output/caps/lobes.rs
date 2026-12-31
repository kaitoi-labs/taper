use super::*;

// Split a lobed outline at radial valleys. Between two valleys, pair
// opposite runs down a common spine. Only the inner ring needs a grid.
pub(super) fn fill(
    ring: &[u32],
    v: &mut Vec<Point>,
    out: &mut Vec<[u32; 3]>,
    center: Point,
    up: bool,
) -> Option<()> {
    let n = ring.len();
    if !(32..=512).contains(&n) || !n.is_multiple_of(2) {
        return None;
    }
    let start = v.len();
    let sign = if up { 1. } else { -1. };
    let at = |i: usize| ring[i % n];
    let radius = |i: usize| {
        let d = sub(v[at(i) as usize], center);
        dot(d, d)
    };
    let mut valleys: Vec<_> = (0..n)
        .filter(|&i| {
            let [a, b, c] = [i + n - 1, i, i + 1].map(|k| v[at(k) as usize]);
            radius(i) < radius(i + n - 1)
                && radius(i) < radius(i + 1)
                && sign * cross(sub(b, a), sub(c, b))[2] < 0.
        })
        .collect();
    // Leave at least four samples per side for the central grid.
    if !(8..=64).contains(&valleys.len()) {
        return None;
    }
    valleys.push(valleys[0] + n);
    let mut cells = Vec::with_capacity(n);
    let mut core = Vec::with_capacity(2 * (valleys.len() - 1));
    for pair in valleys.windows(2) {
        let [mut a, mut b] = [pair[0], pair[1]];
        if b - a < 4 || !(b - a).is_multiple_of(2) {
            return None;
        }
        core.extend([at(a), v.len() as u32]);
        loop {
            let mut p = mix(v[at(a) as usize], v[at(b) as usize], 0.5);
            // Set the last cross edge back to leave room for a quad at the tip.
            if b - a == 2 {
                p = mix(p, v[v.len() - 1], 0.5);
            }
            let j = v.len() as u32;
            v.push(p);
            if a != pair[0] {
                cells.extend([[at(a - 1), at(a), j, j - 1], [j - 1, j, at(b), at(b + 1)]]);
            }
            if b - a == 2 {
                cells.push([at(a), at(a + 1), at(b), j]);
                break;
            }
            a += 1;
            b -= 1;
        }
    }
    // The valleys surround a near-circular center. Favor balanced
    // sides even when several choices have the same corner angle.
    cells.extend(rect::grid(&core, v, out, true, core.len() / 4)?);
    relax::improve(v, start, &cells, sign, Smooth::Balance)?;
    emit(v, out, cells, sign)
}
