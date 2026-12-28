//! Local refinement of a user-indicated dark spot. No object class assumptions.
use crate::{
    plane::{distance, Point},
    Result, Size,
};
use std::f64::consts::PI;

fn percentile(hist: &[usize; 256], rank: usize) -> usize {
    let mut n = 0;
    for (v, k) in hist.iter().enumerate() {
        n += k;
        if n > rank {
            return v;
        }
    }
    255
}
/// Search a bounded neighborhood for a single isolated, filled circular or elliptical mark.
/// A weak, clipped or ambiguous feature cannot silently become a calibration point.
pub fn dark_mark((size, bytes): (Size, &[u8]), hint: Point, radius: u32) -> Result<Point> {
    if !(3..=64).contains(&radius) || bytes.len() != size.pixels()? as usize * 4 {
        return Err("invalid_patch");
    }
    let r = radius as f64;
    let margin = (radius * 2 + 2) as usize;
    let side = margin * 2 + 1;
    if !hint.iter().zip([size.0, size.1]).all(|(&p, n)| {
        p.is_finite() && p >= margin as f64 && p.round() + (margin as f64) < n as f64
    }) {
        return Err("patch_outside_frame");
    }
    let origin = hint.map(|v| v.round() as usize - margin);
    let mut values = Vec::with_capacity(side * side);
    let mut hist = [0; 256];
    for y in 0..side {
        let start = ((origin[1] + y) * size.0 as usize + origin[0]) * 4;
        for p in bytes[start..start + side * 4].as_chunks::<4>().0 {
            if p[3] < 128 {
                return Err("transparent_patch");
            }
            let v = (77 * p[0] as usize + 150 * p[1] as usize + 29 * p[2] as usize) >> 8;
            hist[v] += 1;
            values.push(v as u8)
        }
    }
    let lo = percentile(&hist, values.len() / 10);
    let hi = percentile(&hist, values.len() * 9 / 10);
    if hi < lo + 40 {
        return Err("low_contrast");
    }
    let threshold = (lo + (hi - lo) * 35 / 100).min(254) as u8;
    let mut result = None;
    let mut stack = Vec::new();
    for start in 0..values.len() {
        if values[start] > threshold {
            continue;
        }
        values[start] = 255;
        stack.push(start);
        let (mut x, mut y, mut xx, mut xy, mut yy, mut count) = (0., 0., 0., 0., 0., 0.);
        let mut clipped = false;
        while let Some(i) = stack.pop() {
            let (u, v) = (i % side, i / side);
            if u == 0 || v == 0 || u == side - 1 || v == side - 1 {
                clipped = true;
                continue;
            }
            let (a, b) = (u as f64, v as f64);
            count += 1.;
            x += a;
            y += b;
            xx += a * a;
            yy += b * b;
            xy += a * b;
            for j in [i - 1, i + 1, i - side, i + side] {
                if values[j] <= threshold {
                    values[j] = 255;
                    stack.push(j)
                }
            }
        }
        // Decline a strongly foreshortened or partly occupied patch. The radius is a hint,
        // never a known physical dimension. Manual visibility labels still take precedence.
        if clipped || !(0.40..=1.75).contains(&(count / (PI * r * r))) {
            continue;
        }
        x /= count;
        y /= count;
        let point = [x + origin[0] as f64, y + origin[1] as f64];
        if distance(point, hint) > r.max(4.) {
            continue;
        }
        xx = xx / count - x * x;
        yy = yy / count - y * y;
        xy = xy / count - x * y;
        let det = xx * yy - xy * xy;
        if det < 0.08 * (xx + yy).powi(2) || count < 0.74 * 4. * PI * det.sqrt() {
            continue;
        }
        if result.is_some() {
            return Err("ambiguous_landmark");
        }
        result = Some(point)
    }
    result.ok_or("unresolved_landmark")
}
