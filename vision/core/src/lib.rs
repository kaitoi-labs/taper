//! Pixel coordinates only. No paths, codecs, UI, engine, JSON, or network.
#![forbid(unsafe_code)]
pub mod edges;
pub mod mark;
pub mod opening;
pub mod plane;
pub mod recover;
pub mod rim;
pub mod track;
pub type Result<T> = std::result::Result<T, &'static str>;
pub type Bounds = [u32; 4];
pub const MAX_PIXELS: u64 = 16_000_000;

#[derive(Copy, Clone, Debug)]
pub struct Size(pub u32, pub u32);

impl Size {
    pub fn pixels(self) -> Result<u64> {
        let n = u64::from(self.0) * u64::from(self.1);
        if n == 0 || n > MAX_PIXELS || self.0.max(self.1) > 8192 {
            return Err("dimensions_out_of_range");
        }
        Ok(n)
    }

    /// Half-open bounds in the EXIF-upright image. Match ties-to-even reference rounding.
    pub fn crop(self, rect: [f64; 4]) -> Result<Bounds> {
        self.pixels()?;
        if !rect.iter().all(|v| (0.0..=1.0).contains(v)) {
            return Err("invalid_region");
        }
        let mut b = [0; 4];
        for (i, span) in [self.0, self.1, self.0, self.1].into_iter().enumerate() {
            b[i] = (rect[i] * span as f64).round_ties_even() as u32;
        }
        if b[0] >= b[2] || b[1] >= b[3] {
            return Err("empty_region");
        }
        Ok(b)
    }
    pub fn same_view(self, other: Self) -> Result<()> {
        self.pixels()?;
        other.pixels()?;
        let a = u64::from(self.0) * u64::from(other.1);
        let b = u64::from(self.1) * u64::from(other.0);
        if a.abs_diff(b) * 100 > b {
            return Err("aspect_mismatch");
        }
        Ok(())
    }

    /// Local scale only. Endpoints in the upright image, centred at integer pixel coordinates.
    pub fn scale(self, [a, b]: [[f64; 2]; 2], mm: f64) -> Result<f64> {
        self.pixels()?;
        let valid = |[x, y]: [f64; 2]| {
            (0.0..self.0 as f64).contains(&x) && (0.0..self.1 as f64).contains(&y)
        };
        if !valid(a) || !valid(b) || !mm.is_finite() || mm <= 0.0 {
            return Err("invalid_anchor");
        }
        let px = (a[0] - b[0]).hypot(a[1] - b[1]);
        let ratio = mm / px;
        if px < 1. || !ratio.is_finite() || ratio <= 0. {
            return Err("invalid_anchor");
        }
        Ok(ratio)
    }

    pub fn fit(self, limit: Self) -> Result<Self> {
        self.pixels()?;
        limit.pixels()?;
        let k = (limit.0 as f64 / self.0 as f64).min(limit.1 as f64 / self.1 as f64);
        let scaled = |n: u32| (k * n as f64).round_ties_even() as u32;
        let result = Self(scaled(self.0), scaled(self.1));
        if result.0 == 0 || result.1 == 0 {
            return Err("region_too_thin");
        }
        Ok(result)
    }
}

#[derive(Debug)]
pub struct Overlap {
    pub intersection: u64,
    pub union: u64,
}

fn light(pixel: &[u8], threshold: u8) -> bool {
    (pixel[0] as u16 + pixel[1] as u16 + pixel[2] as u16) >= 3 * threshold as u16
}

/// Explicit white-background probe. This never identifies materials or physical depth.
pub fn overlap(
    photo: (Size, &[u8]),
    model: (Size, &[u8]),
    threshold: u8,
    rect: [f64; 4],
) -> Result<Option<Overlap>> {
    let (p, src) = photo;
    let (m, rgba) = model;
    p.same_view(m)?;
    if src.len() != 4 * p.pixels()? as usize || rgba.len() != 4 * m.pixels()? as usize {
        return Err("invalid_stride");
    }
    let [x0, y0, x1, y1] = m.crop(rect)?;
    // Sample pixel centres on the model grid. No local re-alignment after an edit.
    let map = |v: u32, from: u32, to: u32| (2 * v + 1) * to / (2 * from);
    let (mut intersection, mut union, mut reference) = (0, 0, 0);
    for y in y0..y1 {
        let py = map(y, m.1, p.1);
        for x in x0..x1 {
            let idx = ((py * p.0 + map(x, m.0, p.0)) * 4) as usize;
            let dark = src[idx + 3] >= 128 && !light(&src[idx..], threshold);
            let object = rgba[((y * m.0 + x) * 4 + 3) as usize] >= 128;
            reference += u64::from(dark);
            union += u64::from(dark || object);
            intersection += u64::from(dark && object);
        }
    }
    Ok((reference > 0).then_some(Overlap {
        intersection,
        union,
    }))
}
