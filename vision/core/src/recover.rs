//! Bounded second look at an unresolved dark landmark. No design coordinates.
use crate::{
    mark::dark_mark,
    plane::{distance, Plane, Point},
    rim::{self, Rim},
    Result, Size,
};

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub pixel: Point,
    pub radius: u32,
}
#[derive(Clone, Copy, Debug)]
pub struct Agreement {
    pub primary: Hit,
    pub witness: Hit,
}
impl Agreement {
    /// Validate the projected boundary twice for recovered opening probes.
    /// Stable dark pixels alone can be a partial opening behind an obstruction.
    pub fn opening(&self, image: (Size, &[u8]), h: &Plane) -> Result<Rim> {
        let check = |p: Hit| rim::locate(image, h, p.pixel, p.radius);
        let a = check(self.primary)?;
        let b = check(self.witness)?;
        if distance(a.candidate, b.candidate) > 1.0
            || distance(a.center, b.center) > 1.0
            || (a.fit_radius_mm - b.fit_radius_mm).abs() > 0.15 * a.fit_radius_mm
        {
            return Err("unstable_rim");
        }
        Ok(a)
    }
}

/// Reuse the strict component detector at up to six scales. The operation is
/// reserved for unresolved areas. An ambiguous or invalid input never retries.
pub fn retry(image: (Size, &[u8]), hint: Point, radius: u32, opening: bool) -> Result<Agreement> {
    let min = if opening { 5 } else { 3 };
    if !(min..=64).contains(&radius) {
        return Err("invalid_patch");
    }
    let mut chosen = None;
    let mut reference = None;
    let step = (radius / 10).max(1) as i32;
    for sign in [-1, 1] {
        let mut last: Option<Hit> = None;
        for i in 1..=3 {
            let r = radius as i32 + sign * i * step;
            if !(min as i32..=64).contains(&r) || (r - radius as i32).unsigned_abs() * 3 > radius {
                break;
            }
            let r = r as u32;
            let pixel = match dark_mark(image, hint, r) {
                Ok(p) => p,
                Err("ambiguous_landmark") => return Err("ambiguous_landmark"),
                Err("unresolved_landmark" | "low_contrast") => {
                    last = None;
                    continue;
                }
                Err("transparent_patch" | "patch_outside_frame") => break,
                Err(e) => return Err(e),
            };
            if distance(hint, pixel) > 0.6 * radius as f64
                || reference.is_some_and(|p| distance(pixel, p) > 1.)
            {
                return Err("unstable_landmark");
            }
            reference.get_or_insert(pixel);
            let hit = Hit { radius: r, pixel };
            if let Some(primary) = last {
                if distance(primary.pixel, pixel) > 1. {
                    return Err("unstable_landmark");
                }
                let pair = Agreement {
                    primary,
                    witness: hit,
                };
                if chosen.is_some_and(|p: Agreement| (p.primary.radius < radius) != (r < radius)) {
                    return Err("ambiguous_landmark");
                }
                chosen.get_or_insert(pair);
            }
            last = Some(hit);
        }
    }
    chosen.ok_or("unresolved_landmark")
}
