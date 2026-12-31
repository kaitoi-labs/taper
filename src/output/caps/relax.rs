//! Recover a distorted four-sided grid without moving any boundary sample.
use super::*;

// For adjacent edges u,v maximize the signed corner quality
// q = 2 det(u,v) / (|u|² + |v|²). Perfect squares score one. A short
// edge beside a long one scores poorly even at a right angle. Each
// pass accumulates the gradient of the squared shortfall at all corners.
// Scale the step by the local edge lengths, independent of model units.
pub(super) fn improve(
    v: &mut [Point],
    start: usize,
    cells: &[[u32; 4]],
    sign: f64,
    mode: Smooth,
) -> Option<()> {
    // Give extremely short boundary edges more influence with a damped
    // step. Ordinary balancing retains its original weights and target.
    let border = matches!(mode, Smooth::Border | Smooth::Uneven);
    let step = if border { 0.3 } else { 1.2 };
    let target = if matches!(mode, Smooth::Balance | Smooth::Oval) {
        0.65
    } else {
        0.5
    };
    let mut delta = vec![([0., 0.], 0.); v.len() - start];
    let passes = match mode {
        Smooth::Oval => 12,
        Smooth::Uneven => 128,
        _ => 64,
    };
    for _ in 0..passes {
        delta.fill(([0., 0.], 0.));
        for c in cells {
            for i in 0..4 {
                let [a, b, d] = [c[i], c[(i + 1) % 4], c[(i + 3) % 4]].map(|i| i as usize);
                let [x, y, _] = sub(v[b], v[a]);
                let [u, w, _] = sub(v[d], v[a]);
                let weight = 1. / (x * x + y * y + u * u + w * w);
                let q = 2. * sign * (x * w - y * u) * weight;
                let weight = if border {
                    weight / q.max(0.1).powi(2)
                } else {
                    weight
                };
                let gap = (target - q).max(0.) * weight;
                let dx = (sign * w - q * x) * gap;
                let dy = (-sign * u - q * y) * gap;
                let du = (-sign * y - q * u) * gap;
                let dw = (sign * x - q * w) * gap;
                for (j, x, y) in [(a, -dx - du, -dy - dw), (b, dx, dy), (d, du, dw)] {
                    if j >= start {
                        let (sum, scale) = &mut delta[j - start];
                        sum[0] += x;
                        sum[1] += y;
                        *scale += weight;
                    }
                }
            }
        }
        for (p, &([x, y], scale)) in v[start..].iter_mut().zip(&delta) {
            if !(scale > 0. && scale.is_finite()) {
                return None;
            }
            p[0] += step * x / scale;
            p[1] += step * y / scale;
        }
    }
    // An almost rectangular corner can still have a very short edge.
    // Reject a new fit below 1/20 of square quality even if angles pass.
    if !matches!(mode, Smooth::Balance) {
        for cell in cells {
            let p = cell.map(|i| v[i as usize]);
            for i in 0..4 {
                let a = sub(p[(i + 1) % 4], p[i]);
                let b = sub(p[(i + 3) % 4], p[i]);
                if 2. * sign * cross(a, b)[2] < 0.05 * (dot(a, a) + dot(b, b)) {
                    return None;
                }
            }
        }
    }
    Some(())
}
