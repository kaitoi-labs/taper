//! Common planar construction shared by CAD and mesh.
use crate::{design::Length, Result};
use std::f64::consts::TAU;
pub fn box_size(size: [Length; 3], bevel: Length) -> Result<[f64; 3]> {
    for s in size {
        s.positive("size")?;
    }
    let [width, depth, height] = size.map(Length::mm);
    if bevel.mm() < 0. || 2. * bevel.mm() >= width.min(depth) {
        return Err("invalid corner bevel".into());
    }
    Ok([width, depth, height])
}
pub fn rectangle(left: f64, right: f64, depth: f64, a: f64, b: f64) -> Vec<[f64; 2]> {
    let y = depth / 2.;
    let mut v = Vec::with_capacity(8);
    v.extend([[right, -y + b], [right, y - b]]);
    if b > 0. {
        v.push([right - b, y])
    }
    if a > 0. {
        v.push([left + a, y])
    }
    v.extend([[left, y - a], [left, -y + a]]);
    if a > 0. {
        v.push([left + a, -y])
    }
    if b > 0. {
        v.push([right - b, -y])
    }
    v
}
pub fn polygon(x: f64, y: f64, r: f64, n: usize) -> Vec<[f64; 2]> {
    (0..n)
        .map(|i| {
            let (s, c) = (TAU * i as f64 / n as f64).sin_cos();
            [x + r * c, y + r * s]
        })
        .collect()
}

type Cubic = [[f64; 2]; 4];

fn split([p, a, b, q]: Cubic, t: f64) -> [Cubic; 2] {
    let mix = |x: [f64; 2], y: [f64; 2]| std::array::from_fn(|i| (1. - t) * x[i] + t * y[i]);
    let (u, v, w) = (mix(p, a), mix(a, b), mix(b, q));
    let (l, r) = (mix(u, v), mix(v, w));
    let m = mix(l, r);
    [[p, u, l, m], [m, r, w, q]]
}

/// The two inner controls carry total weight 3t(1-t) <= 3/4.
/// Distance to a finite chord is convex, including past either end.
fn fits([p, a, b, q]: Cubic, error: f64) -> bool {
    [a, b]
        .iter()
        .all(|&v| 0.75 * segment_distance(v, p, q) <= error)
}

pub(crate) fn segment_distance([x, y]: [f64; 2], p: [f64; 2], q: [f64; 2]) -> f64 {
    let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
    let (x, y) = (x - p[0], y - p[1]);
    let t = ((x * dx + y * dy) / (dx * dx + dy * dy).max(f64::MIN_POSITIVE)).clamp(0., 1.);
    (x - t * dx).hypot(y - t * dy)
}

/// Try short, evenly spaced runs before bisecting. This avoids rounding
/// every bend up to the next power of two or leaving a tiny last segment.
pub(crate) fn cubic(
    out: &mut Vec<[Length; 2]>,
    controls: [[Length; 2]; 3],
    tolerance: Length,
    limit: usize,
) -> Result<()> {
    let start = *out.last().ok_or("cubic needs a preceding profile point")?;
    let [a, b, end] = controls;
    // Reserve a nanometre for rounding endpoints to the design grid.
    let error = (tolerance.positive("cubic chord tolerance")?.nm() - 1) as f64;
    let mut stack = vec![[start, a, b, end].map(|p| p.map(|v| v.nm() as f64))];
    'piece: while let Some(curve) = stack.pop() {
        let before = out.len();
        // Reserve one endpoint per pending piece and one for closure.
        let available = (limit + 1).saturating_sub(before + stack.len());
        for count in 1..=available.min(5) {
            let mut tail = curve;
            for left in (1..=count).rev() {
                let [head, rest] = split(tail, 1. / left as f64);
                if !fits(head, error) {
                    break;
                }
                let [x, y] = head[3].map(|v| Length::nanometres(v.round() as i64));
                out.push([x?, y?]);
                if left == 1 {
                    continue 'piece;
                }
                tail = rest;
            }
            out.truncate(before);
        }
        if available < 2 {
            return Err(format!("profile exceeds {limit} points. Increase cubic chord tolerance or split the profile"));
        }
        let [l, r] = split(curve, 0.5);
        stack.extend([r, l]);
    }
    Ok(())
}

/// Match all four quarter circles, even after a change of aspect ratio.
/// The result is a literal polygon shared by every consumer of a profile.
pub(crate) fn rounded([x, y, w, h, r, tol]: [Length; 6]) -> Result<Vec<Length>> {
    let r = r.positive("radius")?.mm();
    let e = tol.positive("chord error")?.mm();
    let dx = w.mm() * 0.5 - r;
    let dy = h.mm() * 0.5 - r;
    if dx < 0.0005 || dy < 0.0005 {
        return Err("rounded width and height must exceed the diameter by at least 1 um".into());
    }
    let step = (1. - (e / r).min(1.)).acos();
    let n = (TAU / 8. / step).ceil() as usize;
    if (n + 1) * 4 > crate::turn::prism::MAX_CORNERS {
        return Err("too many rounded vertices, increase chord error".into());
    }
    let mut out = vec![];
    for (i, [a, b]) in [[dx, -dy], [dx, dy], [-dx, dy], [-dx, -dy]]
        .iter()
        .enumerate()
    {
        for j in 0..=n {
            let (s, c) = ((i as f64 - 1. + j as f64 / n as f64) * TAU / 4.).sin_cos();
            for v in [x.mm() + a + r * c, y.mm() + b + r * s] {
                out.push(Length::nanometres((v * 1e6).round() as i64)?);
            }
        }
    }
    out.rotate_right(2);
    Ok(out)
}
