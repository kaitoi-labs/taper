//! Map a drill in local coordinates onto the near and far wall. In the
//! sheared height z - slope*x its section is an ellipse on both walls.
use super::*;
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Crossing {
    pub tool: Tool,
    pub slope: f64,
    pub offset: f64,
    stretch: f64,
    pub(crate) reach: f64,
}
impl Crossing {
    pub(super) fn apply(
        bands: &[Band],
        cut: Cut,
        tool: Tool,
        volume: &mut f64,
        patches: &mut Vec<Patch>,
        openings: &mut Vec<(Band, f64, f64, Option<Patch>)>,
    ) -> Result<f64> {
        if cut.tilt.unsigned_abs() >= 90 {
            return Err("tilt must be between -90 and 90 degrees".into());
        }
        let slope = -f64::from(cut.tilt).to_radians().tan();
        let stretch = slope.hypot(1.);
        let offset = cut.offset.mm();
        let mut surfaces = [None; 2];
        let mut walls = vec![];
        let err =
            "offset or tilted drill needs a straight or conical annular wall and clear inner bore";
        for &b in bands {
            let [a, z] = [b.a[1], b.b[1]];
            let reach = slope.abs() * b.a[0].max(b.b[0]) + tool.r * stretch;
            if a.max(z) < tool.z - reach - CLEAR || a.min(z) > tool.z + reach + CLEAR {
                continue;
            }
            if b.center.is_some()
                || a == z
                || (slope * b.radial_slope()).abs() >= 0.5
                || b.a[0].min(b.b[0]) <= offset.abs() + tool.r + CLEAR
                || a.min(z) >= tool.z - reach - CLEAR
                || a.max(z) <= tool.z + reach + CLEAR
            {
                return Err(err.into());
            }
            surfaces[usize::from(a < z)] = Some(b);
            walls.push(b)
        }
        let [Some(inner), Some(outer)] = surfaces else {
            return Err(err.into());
        };
        if walls.len() != 2 || inner.radius(tool.z) >= outer.radius(tool.z) {
            return Err(err.into());
        }
        let reach = outer.a[0].max(outer.b[0]) * slope.abs() + tool.r * stretch + CLEAR;
        let c = Self {
            tool,
            slope,
            offset,
            stretch,
            reach,
        };
        for b in walls {
            let z = tool.z;
            if b.a[1].min(b.b[1]) >= z - reach || b.a[1].max(b.b[1]) <= z + reach {
                return Err(err.into());
            }
            for (side, lo, hi) in [
                (-1, z - reach, z - tool.r),
                (0, z - tool.r, z + tool.r),
                (1, z + tool.r, z + reach),
            ] {
                openings.push((b, lo, hi, Some(Window(b, c, side))))
            }
        }
        patches.push(Tunnel(c, [inner, outer]));
        // Integrate the chord length across the two walls in the plane
        // perpendicular to the drill. The slant increases lengths by sec(tilt).
        let f = |t: f64| {
            let y = offset + tool.r * t.sin();
            let half = tool.r * t.cos();
            if inner.radial_slope() == 0. && outer.radial_slope() == 0. {
                return 4. * stretch * half.powi(2) * (axial(outer.a[0], y) - axial(inner.a[0], y));
            }
            let dz = stretch * half;
            half * integrate(tool.z - dz, tool.z + dz, |h| {
                let width = |b: Band| {
                    let d = 1. - (b.radial_slope() * slope).powi(2);
                    2. * (b.radius(h).powi(2) - d * y * y).sqrt() / d
                };
                width(outer) - width(inner)
            })
        };
        for i in -4..4 {
            *volume -= integrate(f64::from(i) * PI / 8., f64::from(i + 1) * PI / 8., f)
        }
        Ok(reach)
    }
    // Intersect x² + y² = (radius(h) + radial_slope * slope * x)² at
    // sheared height h = z - slope * x. Both roots straddle the axis.
    fn abscissa(self, b: Band, h: f64, y: f64) -> f64 {
        b.intersect(self.slope, h, y)
    }
}
impl Band {
    pub(super) fn intersect(self, slope: f64, h: f64, y: f64) -> f64 {
        let b = self;
        let m = b.radial_slope() * slope;
        let r = b.radius(h);
        if m == 0. {
            return axial(r, y);
        }
        let d = 1. - m * m;
        (r * m + (r * r - d * y * y).sqrt()) / d
    }
}
impl Crossing {
    pub(super) fn tunnel(self, [ri, ro]: [Band; 2], u: f64, v: f64) -> Point {
        let [y, z] = self.tool.section(PI * (v - 0.5));
        let y = y + self.offset;
        let h = self.tool.z + (z - self.tool.z) * self.stretch;
        let x = self.abscissa(ri, h, y) * (1. - u) + self.abscissa(ro, h, y) * u;
        [x, y, h + self.slope * x]
    }
    pub(super) fn wall(self, b: Band, zone: i8, u: f64, v: f64) -> Point {
        let r = b.a[0];
        let v = if b.a[1] < b.b[1] { v } else { 1. - v };
        let (t, w) = match zone {
            -1 => (0., v),
            0 => (v, 1.),
            _ => (1., 1. - v),
        };
        let [y, z] = self.tool.section(PI * (t - 0.5));
        let h = self.tool.z + (z - self.tool.z) * self.stretch;
        let side = self.offset + y;
        let start = if b.radial_slope() == 0. {
            (side / r).asin()
        } else {
            side.atan2(self.abscissa(b, h, side))
        } * w;
        let (s, c) = (start + (FRAC_PI_2 - start) * u).sin_cos();
        let x = b.radius(h) * c / (1. - b.radial_slope() * self.slope * c);
        let z = self.tool.z
            + w * ((z - self.tool.z) * self.stretch + self.slope * x)
            + (1. - w) * f64::from(zone) * self.reach;
        let radius = b.radius(z);
        [radius * c, radius * s, z]
    }
}

impl Band {
    pub(super) fn radial_slope(self) -> f64 {
        (self.b[0] - self.a[0]) / (self.b[1] - self.a[1])
    }
}
