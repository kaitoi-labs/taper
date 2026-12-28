//! Metric coordinates on a single plane. No lens or depth inference.
use super::Result;
pub type Point = [f64; 2];

pub fn distance(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn area(a: Point, b: Point, c: Point) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}
fn normalized(points: &[Point]) -> Result<(Point, f64)> {
    if points
        .iter()
        .flatten()
        .any(|x| !x.is_finite() || x.abs() > 1e8)
    {
        return Err("invalid_coordinate");
    }
    let n = points.len() as f64;
    let center = [0, 1].map(|i| points.iter().map(|p| p[i]).sum::<f64>() / n);
    let (mut xx, mut xy, mut yy) = (0., 0., 0.);
    for (i, &p) in points.iter().enumerate() {
        if points[..i].iter().any(|&q| distance(p, q) < 1e-7) {
            return Err("duplicate_position");
        }
        let [x, y] = sub(p, center, 1.);
        xx += x * x;
        xy += x * y;
        yy += y * y;
    }
    if xx * yy - xy * xy <= 1e-4 * (xx + yy).powi(2) {
        return Err("poor_landmark_spread");
    }
    Ok((center, ((xx + yy) / n).sqrt()))
}
fn sub(a: Point, c: Point, s: f64) -> Point {
    [(a[0] - c[0]) / s, (a[1] - c[1]) / s]
}

// Insert two equations at a time. Givens rotations avoid squaring the condition number.
type Rows<const N: usize> = [[f64; 9]; N];
fn insert(r: &mut Rows<8>, mut row: [f64; 9]) {
    for (i, base) in r.iter_mut().enumerate() {
        let norm = base[i].hypot(row[i]);
        if norm <= 1e-14 {
            continue;
        }
        let (c, s) = (base[i] / norm, row[i] / norm);
        for j in i..=8 {
            (base[j], row[j]) = (c * base[j] + s * row[j], -s * base[j] + c * row[j]);
        }
    }
}
fn solve(r: Rows<8>) -> Result<[f64; 8]> {
    let mut h = [0.; 8];
    for i in (0..8).rev() {
        if r[i][i].abs() < 1e-6 {
            return Err("unstable_alignment");
        }
        h[i] = (r[i][8] - (i + 1..8).map(|j| r[i][j] * h[j]).sum::<f64>()) / r[i][i];
    }
    Ok(h)
}
#[derive(Debug)]
pub struct Plane {
    pub origin_mm: Point,
    pub origin_px: Point,
    pub scale_mm: f64,
    pub scale_px: f64,
    pub map: [f64; 8],
    boundary: Vec<Point>,
}

impl Plane {
    pub fn fit(pairs: &[(Point, Point)]) -> Result<Self> {
        if !(4..=64).contains(&pairs.len()) {
            return Err("fit_count");
        }
        let (src, dst): (Vec<_>, Vec<_>) = pairs.iter().copied().unzip();
        let (origin_mm, scale_mm) = normalized(&src)?;
        let (origin_px, scale_px) = normalized(&dst)?;
        let mut r = [[0.; 9]; 8];
        for &(a, b) in pairs {
            let [x, y] = sub(a, origin_mm, scale_mm);
            let [u, v] = sub(b, origin_px, scale_px);
            insert(&mut r, [x, y, 1., 0., 0., 0., -u * x, -u * y, u]);
            insert(&mut r, [0., 0., 0., x, y, 1., -v * x, -v * y, v]);
        }
        let model = Self {
            origin_mm,
            origin_px,
            scale_mm,
            scale_px,
            map: solve(r)?,
            boundary: hull(src),
        };
        for &(a, _) in pairs {
            let p = model.pixel(a)?;
            if distance(model.unproject(p)?, a) > 1e-6 * scale_mm {
                return Err("unstable_alignment");
            }
        }
        Ok(model)
    }
    fn pixel(&self, p: Point) -> Result<Point> {
        let [x, y] = sub(p, self.origin_mm, self.scale_mm);
        let [a, b, c, d, e, f, g, h] = self.map;
        let w = 1. + g * x + h * y;
        if !w.is_finite() || w < 0.05 {
            return Err("plane_horizon");
        }
        let k = self.scale_px / w;
        Ok([
            self.origin_px[0] + k * (a * x + b * y + c),
            self.origin_px[1] + k * (d * x + e * y + f),
        ])
    }
    fn unproject(&self, p: Point) -> Result<Point> {
        let [x, y] = sub(p, self.origin_px, self.scale_px);
        let [a, b, c, d, e, f, g, h] = self.map;
        let (a, b, d, e) = (a - x * g, b - x * h, d - y * g, e - y * h);
        let det = a * e - b * d;
        if !det.is_finite() || det.abs() < 1e-6 {
            return Err("unstable_alignment");
        }
        let k = self.scale_mm / det;
        Ok([
            self.origin_mm[0] + k * ((x - c) * e - b * (y - f)),
            self.origin_mm[1] + k * (a * (y - f) - (x - c) * d),
        ])
    }
    pub fn project(&self, p: Point) -> Result<Point> {
        if p.iter().any(|x| !x.is_finite() || x.abs() > 1e8) {
            return Err("invalid_coordinate");
        }
        self.pixel(p)
    }
    /// Never promote extrapolated points to metric observations.
    pub fn measure(&self, p: Point) -> Result<(Point, f64)> {
        let xy = self.unproject(p)?;
        let ring = &self.boundary;
        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            if area(*a, *b, xy) < -1e-8 * self.scale_mm.powi(2) {
                return Err("outside_anchors");
            }
        }
        // Local sensitivity in mm to a one-pixel shift, sampled along eight directions.
        let mut delta: f64 = 0.;
        for i in 0..8 {
            let (dy, dx) = (std::f64::consts::FRAC_PI_4 * i as f64).sin_cos();
            delta = delta.max(distance(xy, self.unproject([p[0] + dx, p[1] + dy])?));
        }
        Ok((xy, delta))
    }
}
fn hull(mut points: Vec<Point>) -> Vec<Point> {
    points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    let mut ring = vec![];
    for _ in 0..2 {
        let start = ring.len();
        for &p in &points {
            while ring.len() >= start + 2
                && area(ring[ring.len() - 2], ring[ring.len() - 1], p) <= 0.
            {
                ring.pop();
            }
            ring.push(p);
        }
        ring.pop();
        points.reverse();
    }
    ring
}
