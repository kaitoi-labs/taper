//! Compare one enclosed background component in a fixed photo crop.
use super::{Bounds, Result, Size};

pub struct Opening {
    /// Inclusive pixel centers, left, top, right, bottom. Photo, saved, candidate.
    pub bounds: [Bounds; 3],
    pub overlap: [[u32; 2]; 2],
    pub lost: u32,
    pub gained: u32,
    pub perimeter: u32,
}

/// Map both renders into the photo grid. Each bit tracks a separate flood so
/// adjacent openings, highlights and other objects cannot cancel out a loss.
pub fn compare(
    photo: Size,
    model: Size,
    frames: [&[u8]; 3],
    rect: [f64; 4],
    [x, y]: [u32; 2],
    threshold: u8,
) -> Result<Option<Opening>> {
    photo.same_view(model)?;
    let [l, t, r, b] = photo.crop(rect)?;
    if !(l..r).contains(&x) || !(t..b).contains(&y) {
        return Err("invalid_opening_seed");
    }
    let (w, h) = (r - l, b - t);
    if w * h > 2_000_000 {
        return Err("opening_region_limit");
    }
    let mut bits = vec![0u8; (w * h) as usize];
    let mut bounds = [[x, y, x, y]; 3];
    let mut stack = Vec::new();
    for (i, frame) in frames.iter().enumerate() {
        let size = if i == 0 { photo } else { model };
        if frame.len() != 4 * size.pixels()? as usize {
            return Err("invalid_stride");
        }
        let flag = 1 << i;
        let mut visit = |idx: u32, pending: &mut Vec<u32>| {
            let seen = &mut bits[idx as usize];
            if *seen & flag != 0 {
                return;
            }
            let u = ((l + idx % w) * 2 + 1) * size.0 / (2 * photo.0);
            let v = ((t + idx / w) * 2 + 1) * size.1 / (2 * photo.1);
            let j = ((v * size.0 + u) * 4) as usize;
            if frame[j + 3] < 128 || (i == 0 && super::light(&frame[j..], threshold)) {
                *seen |= flag;
                pending.push(idx);
            }
        };
        visit((y - t) * w + x - l, &mut stack);
        if stack.is_empty() {
            return Ok(None);
        }
        let [left, top, right, bottom] = &mut bounds[i];
        while let Some(idx) = stack.pop() {
            let (u, v) = (idx % w, idx / w);
            if u == 0 || u + 1 == w || v == 0 || v + 1 == h {
                return Ok(None);
            }
            *left = (*left).min(l + u);
            *top = (*top).min(t + v);
            *right = (*right).max(l + u);
            *bottom = (*bottom).max(t + v);
            for next in [idx - 1, idx + 1, idx - w, idx + w] {
                visit(next, &mut stack);
            }
        }
        if *right - *left < 2 || *bottom - *top < 2 {
            return Ok(None);
        }
    }
    // Bit order from low to high is photo, saved, candidate. A lost
    // pixel used to match the photo and now disagrees, or vice versa.
    let mut counts = [0u32; 8];
    let mut perimeter = 0;
    let stride = w as usize;
    for (i, &mask) in bits.iter().enumerate() {
        counts[mask as usize] += 1;
        if mask & 1 != 0 {
            for j in [i - 1, i + 1, i - stride, i + stride] {
                perimeter += u32::from(bits[j] & 1 == 0);
            }
        }
    }
    let overlap = [2, 4].map(|m| {
        let neither = counts[0] + counts[6 - m];
        [counts[1 + m] + counts[7], w * h - neither]
    });
    Ok(Some(Opening {
        bounds,
        overlap,
        lost: counts[3] + counts[4],
        gained: counts[2] + counts[5],
        perimeter,
    }))
}
