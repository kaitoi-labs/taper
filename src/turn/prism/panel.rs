//! Lift the horizontal faces of a prism onto one tensor-product height
//! field. The arrangement still owns cuts, overlaps and shared boundaries.
use super::*;
mod dish;
mod follow;
pub(crate) use follow::imprint;
mod sample;
pub use dish::Dish;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Form {
    pub rows: Vec<(Length, Vec<[Length; 2]>)>,
    pub datum: Option<Length>,
    pub bowl: Option<String>,
    /// Lettering. Its mesh always follows the surface it is printed on.
    pub print: bool,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Panel {
    pub stock: Extruded,
    pub(crate) volume: f64,
    grid: Vec<Vec<Point>>,
    datum: Option<f64>,
    fixed_top: f64,
    pub(crate) seat: Option<(usize, Point, f64)>,
    pub(crate) print: bool,
}

// de Casteljau on at most four poles (five for the antiderivative).
fn curve(mut p: [f64; 5], n: usize, t: f64) -> f64 {
    for end in (1..n).rev() {
        for i in 0..end {
            p[i] += t * (p[i + 1] - p[i]);
        }
    }
    p[0]
}
fn uniform(xs: impl Iterator<Item = f64>) -> Result<()> {
    let values: Vec<_> = xs.collect();
    if !(2..=4).contains(&values.len())
        || values[1] <= values[0]
        || values
            .windows(3)
            .any(|v| (v[2] - 2. * v[1] + v[0]).abs() > EPS)
    {
        return Err("skin requires 2 to 4 evenly spaced, increasing coordinates per axis".into());
    }
    Ok(())
}
impl Panel {
    pub fn poles(&self) -> &[Vec<Point>] {
        &self.grid
    }
    pub fn datum(&self) -> Option<f64> {
        self.datum
    }
    // XY bounds in the shared undeformed chart. The arrangement splits
    // circular edges at extrema before constructing cap rings.
    pub(crate) fn interfaces(&self) -> impl Iterator<Item = (bool, f64, V, V)> + '_ {
        self.stock.boundary.faces.iter().filter_map(|f| {
            let up = f.cap?;
            let z = f.rings[0][0].a[2];
            if !self.follows(z) {
                return None;
            }
            let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
            for e in &f.rings[0] {
                for k in 0..2 {
                    lo[k] = lo[k].min(e.a[k]);
                    hi[k] = hi[k].max(e.a[k]);
                }
            }
            Some((up, z, lo, hi))
        })
    }
    /// Height between the lowest and highest flat level.
    pub(crate) fn thickness(&self) -> f64 {
        let (lo, hi) = self.stock.boundary.z_range();
        hi - lo
    }
    pub fn bowl(&self) -> Option<(Point, f64)> {
        self.seat.map(|(_, c, r)| (c, r))
    }
    pub(crate) fn follows(&self, z: f64) -> bool {
        !self.grid.is_empty() && self.datum.is_none_or(|h| z > h + EPS)
    }
    fn limits(&self) -> [Point; 2] {
        [self.grid[0][0], *self.grid.last().unwrap().last().unwrap()]
    }
    fn value(&self, [x, y]: V, integral: bool) -> f64 {
        let [lo, hi] = self.limits();
        let w = hi[0] - lo[0];
        let mut out = [0.; 5];
        let t = (x - lo[0]) / w;
        for (i, row) in self.grid.iter().enumerate() {
            let mut z = [0.; 5];
            let n = row.len();
            for (j, p) in row.iter().enumerate() {
                if integral {
                    z[j + 1] = z[j] + w * p[2] / n as f64;
                } else {
                    z[j] = p[2];
                }
            }
            out[i] = curve(z, n + usize::from(integral), t);
        }
        curve(out, self.grid.len(), (y - lo[1]) / (hi[1] - lo[1]))
    }
    pub(crate) fn at(&self, mut p: Point) -> Point {
        if self.follows(p[2]) {
            p[2] += self.value(xy(p), false);
        }
        p
    }
    // Interior triangulation has no bearing on specular reflections.
    // Keep the vertical sides and all stationary planes independent.
    pub(crate) fn normal(&self, v: Point, n: Point) -> Point {
        if let Some((_, c, r)) = self.seat {
            let d: Point = std::array::from_fn(|i| c[i] - v[i]);
            if d[2] >= -EPS && (d.iter().map(|x| x * x).sum::<f64>().sqrt() - r).abs() < EPS {
                return d;
            }
        }
        if self.grid.is_empty() || n[2].abs() < 1e-10 || v[2] <= self.fixed_top + EPS {
            return n;
        }
        let [lo, hi] = self.limits();
        let [dx, dy] = [hi[0] - lo[0], hi[1] - lo[1]];
        let (u, t) = ((v[0] - lo[0]) / dx, (v[1] - lo[1]) / dy);
        let (nx, ny) = (self.grid[0].len(), self.grid.len());
        // Differentiate the control net. Derivative poles are first
        // differences multiplied by the degree in that direction.
        let derivative = |p: [f64; 5], n: usize, x| {
            let mut d = [0.; 5];
            for j in 1..n {
                d[j - 1] = p[j] - p[j - 1]
            }
            curve(d, n - 1, x) * (n - 1) as f64
        };
        let mut rows = [0.; 5];
        let mut du = [0.; 5];
        for (i, row) in self.grid.iter().enumerate() {
            let mut h = [0.; 5];
            for (j, p) in row.iter().enumerate() {
                h[j] = p[2]
            }
            rows[i] = curve(h, nx, u);
            du[i] = derivative(h, nx, u);
        }
        [-curve(du, ny, t) / dx, -derivative(rows, ny, t) / dy, 1.].map(|x| x * n[2].signum())
    }
    // Green's theorem on oriented loops. Gauss quadrature is exact for
    // straight segments. Split circular edges into at most 45 degree spans.
    fn displacement(&self, e: Edge) -> f64 {
        let n = (e.angle.abs() * 4. / std::f64::consts::PI).ceil().max(1.) as usize;
        let mut sum = 0.;
        for (t, w) in [
            (0.1834346424956498, 0.362683783378362),
            (0.525532409916329, 0.3137066458778873),
            (0.7966664774136267, 0.2223810344533745),
            (0.9602898564975363, 0.1012285362903763),
        ] {
            for i in 0..n {
                for s in [t, -t] {
                    let p = xy(e.at((i as f64 + 0.5 * (1. + s)) / n as f64));
                    let dy = if e.angle == 0. {
                        e.b[1] - e.a[1]
                    } else {
                        e.angle * (p[0] - e.center[0])
                    };
                    sum += dy * self.value(p, true) * w;
                }
            }
        }
        sum / (2 * n) as f64
    }
    pub(crate) fn resolve(
        blank: &Blank,
        tools: &BTreeMap<String, Prism>,
        form: &Form,
    ) -> Result<Self> {
        if !matches!(blank, Blank::Polygon { .. } | Blank::RoundedPolygon { .. }) {
            return Err("form a panel from an extruded outline".into());
        }
        if form.datum.is_some() && form.rows.is_empty() {
            return Err("datum requires skin".into());
        }
        let stock = Extruded::resolve(blank, tools)?;
        let mut p = Panel {
            volume: stock.boundary.volume,
            stock,
            grid: vec![],
            datum: form.datum.map(|d| d.mm()),
            fixed_top: f64::NEG_INFINITY,
            seat: None,
            print: form.print,
        };
        if let Some(name) = &form.bowl {
            let (i, c, r) = socket(&p.stock.boundary, name)?;
            p.seat = Some((i, c, r));
            if *p.datum.get_or_insert(c[2]) < c[2] {
                return Err("bowl equator must stay below or at datum".into());
            }
            p.volume -= TAU / 3. * r.powi(3);
        }
        if !form.rows.is_empty() {
            uniform(form.rows.iter().map(|(y, _)| y.mm()))?;
            let xs = &form.rows[0].1;
            uniform(xs.iter().map(|x| x[0].mm()))?;
            let mut min = 0_f64;
            for (y, row) in &form.rows {
                if row.iter().map(|p| p[0]).ne(xs.iter().map(|p| p[0])) {
                    return Err("all skin rows must share X coordinates".into());
                }
                p.grid.push(
                    row.iter()
                        .map(|v| {
                            min = min.min(v[1].mm());
                            [v[0].mm(), y.mm(), v[1].mm()]
                        })
                        .collect(),
                );
            }
            let [lo, hi] = p.limits();
            let mut lowest = f64::INFINITY;

            for f in &p.stock.boundary.faces {
                if f.cap.is_none() {
                    continue;
                }
                for &e in f.rings.iter().flatten() {
                    if (0..2).any(|k| e.a[k] < lo[k] - EPS || e.a[k] > hi[k] + EPS) {
                        return Err("skin grid must cover the entire XY footprint".into());
                    }
                    if p.follows(e.a[2]) {
                        lowest = lowest.min(e.a[2]);
                        p.volume += p.displacement(e);
                    } else {
                        p.fixed_top = p.fixed_top.max(e.a[2]);
                    }
                }
            }
            if !lowest.is_finite() || lowest + min <= p.fixed_top + EPS {
                return Err("skin must leave every moving level above the fixed levels. Raise the deck or reduce negative offsets".into());
            }
        } else if p.seat.is_none() {
            return Err("provide a skin or a bowl".into());
        }
        if !(p.volume.is_finite() && p.volume > 0.) {
            return Err("invalid panel volume".into());
        }
        Ok(p)
    }
}

fn socket(body: &Boundary, name: &str) -> Result<(usize, Point, f64)> {
    let Some(Prism {
        add: false,
        heights,
        outline: Footprint::Disk { center, diameter },
    }) = body.tools.get(name)
    else {
        return Err(format!("bowl needs a named cutCylinder, got {name}"));
    };
    let center = center.map(|v| v.mm());
    let z = heights[0].mm();
    let r = diameter.mm() / 2.;
    let c = lift(center, z);
    let floor = body
        .faces
        .iter()
        .position(|f| {
            f.cap == Some(true)
                && f.rings.len() == 1
                && f.rings[0].iter().all(|e| {
                    e.angle > 0.
                        && (e.a[2] - z).abs() < EPS
                        && norm(sub(e.center, center)) < EPS
                        && (norm(sub(xy(e.a), center)) - r).abs() < EPS
                })
        })
        .ok_or("bowl requires one uninterrupted circular floor")?;
    // The disk must be backed by material over the full depth. A conservative
    // circular bound for each curved wall rejects uncertain close clearances.
    if body.z_range().0 >= z - r - EPS {
        return Err("bowl would break through the base".into());
    }
    for f in &body.faces {
        let e = f.rings[0][0];
        if f.cap.is_some() {
            let h = e.a[2];
            if h < z - EPS
                && h >= z - r - EPS
                && cap::contains(&f.rings[0], center)
                && !f.rings[1..].iter().any(|ring| cap::contains(ring, center))
            {
                return Err("bowl meets a lower face".into());
            }
            continue;
        }
        if e.a[2] >= z - EPS || f.rings[0][f.upper()].a[2] < z - r - EPS {
            continue;
        }
        let distance = if e.angle == 0. {
            let a = sub(center, xy(e.a));
            let d = sub(xy(e.b), xy(e.a));
            let t = (dot(a, d) / dot(d, d)).clamp(0., 1.);
            norm(sub(a, d.map(|v| v * t)))
        } else {
            (norm(sub(e.center, center)) - norm(sub(e.center, xy(e.a)))).abs()
        };
        if distance <= r + EPS {
            return Err("bowl needs uninterrupted material around the hemisphere".into());
        }
    }
    Ok((floor, c, r))
}
