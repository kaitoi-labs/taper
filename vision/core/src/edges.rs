//! Signed errors in the reference pixel grid. Never register or deform a render.
use super::{Bounds, Result, Size};

#[derive(Clone, Copy)]
pub struct Edges {
    pub row: u32,
    pub left: f64,
    pub right: f64,
}

impl Edges {
    pub fn center_shift(self) -> f64 {
        (self.right + self.left) / 2.
    }

    pub fn half_width_error(self) -> f64 {
        (self.right - self.left) / 2.
    }

    /// A one-sided miss, or a moving center with a changing width, is ambiguous.
    pub fn pattern(self, tolerance: f64) -> &'static str {
        let (l, r) = (self.left, self.right);
        if l.abs().max(r.abs()) <= tolerance {
            "within_tolerance"
        } else if l.abs().min(r.abs()) <= tolerance {
            "mixed"
        } else if self.center_shift().abs() <= tolerance {
            if l < 0. {
                "wider"
            } else {
                "narrower"
            }
        } else if self.half_width_error().abs() <= tolerance {
            if l < 0. {
                "shift_left"
            } else {
                "shift_right"
            }
        } else {
            "mixed"
        }
    }
}

/// Compare a measured row with exactly one unbroken, unclipped run of opaque pixels.
/// Pixel centers are indexed from zero. Map each render independently.
pub fn residual(
    reference: Size,
    (size, rgba): (Size, &[u8]),
    [x0, y0, x1, y1]: Bounds,
    (row, left, right): (u32, f64, f64),
) -> Result<Option<Edges>> {
    reference.same_view(size)?;
    if rgba.len() != 4 * size.pixels()? as usize {
        return Err("invalid_stride");
    }
    if x1 > size.0 || y1 > size.1 || x0 >= x1 || y0 >= y1 {
        return Err("invalid_bounds");
    }
    let y = (2 * row as u64 + 1) * size.1 as u64 / (2 * reference.1 as u64);
    if !(u64::from(y0)..u64::from(y1)).contains(&y) {
        return Ok(None);
    }
    let mut ends = None;
    for x in x0..x1 {
        if rgba[((y as u32 * size.0 + x) * 4 + 3) as usize] >= 128 {
            let (_, end) = ends.get_or_insert((x, x));
            if x > *end + 1 {
                return Ok(None);
            }
            *end = x;
        }
    }
    let to_ref = |x: u32| (x as f64 + 0.5) * reference.0 as f64 / size.0 as f64 - 0.5;
    Ok(ends.and_then(|(a, b)| {
        (x0 < a && a < b && b + 1 < x1).then(|| Edges {
            row: y as u32,
            left: to_ref(a) - left,
            right: to_ref(b) - right,
        })
    }))
}
