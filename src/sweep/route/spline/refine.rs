//! Refine the two periodic cubics to the union of their knots. Work on
//! the finished rails so the original height fits and slopes survive.
use super::*;

pub(super) fn align(lower: &mut Route, upper: &mut Route) {
    let (n, m) = (lower.corners.len(), upper.corners.len());
    if n == m {
        return;
    }
    // Integer ticks on a turn of n*m. At most n+m-1 spans, even for
    // coprime counts. Each interval is at most 128 ticks.
    let mut knots: Vec<_> = (0..=n)
        .map(|i| i * m)
        .chain((1..m).map(|i| i * n))
        .collect();
    knots.sort_unstable();
    knots.dedup();
    let widths: Vec<_> = knots.windows(2).map(|w| (w[1] - w[0]) as u16).collect();
    insert(lower, &knots, &widths, m);
    insert(upper, &knots, &widths, n);
    if widths.iter().any(|&w| w != widths[0]) {
        lower.spline = Some(widths.into_boxed_slice());
    }
}

fn insert(r: &mut Route, knots: &[usize], widths: &[u16], step: usize) {
    let n = r.corners.len();
    let count = widths.len();
    if n == count {
        return;
    }
    let spans = r.spans();
    let mut curves = Vec::with_capacity(spans * count);
    for j in 0..count {
        // The new control is the cubic blossom at these three adjacent
        // knots, expressed in the old span's coordinates. The two outer
        // weights are products. Constant and linear precision give the rest.
        let k = knots[j] / step;
        let y = (knots[j] % step) as f64 / step as f64;
        let x = y - f64::from(widths[(j + count - 1) % count]) / step as f64;
        let z = y + f64::from(widths[j]) / step as f64;
        let a = (1. - x) * (1. - y) * (1. - z) / 6.;
        let d = x * y * z / 6.;
        let c = (x + y + z) / 3. + a - 2. * d;
        for i in 0..spans {
            let at = |offset| &r.curves[((k + offset) % n) * spans + i];
            let mut rail = at(0).clone();
            // Centers are common to all columns.
            for (h, p) in rail.0.iter_mut().enumerate() {
                for (axis, v) in p.iter_mut().enumerate().take(2) {
                    let delta = |offset| at(offset).0[h][axis] - *v;
                    *v += a * delta(n - 1) + c * delta(1) + d * delta(2);
                }
            }
            curves.push(rail);
        }
    }
    let Source::Sections(rows) = &mut r.source else {
        unreachable!()
    };
    for (i, row) in rows.iter_mut().enumerate() {
        let z = row[0][2];
        *row = curves
            .chunks_exact(spans)
            .map(|rail| {
                let [x, y, ..] = if i == spans {
                    rail[i - 1].0[3]
                } else {
                    rail[i].0[0]
                };
                [x, y, z]
            })
            .collect();
    }
    r.corners = rows[0]
        .iter()
        .map(|p| [p[0] - r.centers[0][0], p[1] - r.centers[0][1]])
        .collect();
    r.curves = curves;
}

// Insert the endpoints of span j to full multiplicity for local Bezier
// evaluation. Each junction is computed identically from either side.
pub(super) fn patch([a, b, c, d]: [&Cubic; 4], widths: &[u16], j: usize) -> [Cubic; 4] {
    let n = widths.len();
    let [p, l, s, r, q] = [n - 2, n - 1, 0, 1, 2].map(|k| f64::from(widths[(j + k) % n]));
    let mix = |u: &Cubic, v: &Cubic, t: f64| {
        let mut out = u.clone();
        for (h, pt) in out.0.iter_mut().enumerate() {
            for (axis, x) in pt.iter_mut().enumerate().take(2) {
                *x += (v.0[h][axis] - *x) * t;
            }
        }
        out
    };
    let lo = mix(b, c, l / (l + s + r));
    let hi = mix(c, b, r / (l + s + r));
    let start = mix(&mix(b, a, s / (p + l + s)), &lo, l / (l + s));
    let end = mix(&hi, &mix(c, d, s / (s + r + q)), s / (s + r));
    [start, lo, hi, end]
}
