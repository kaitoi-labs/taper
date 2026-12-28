//! Ruled or cubic levels with optional translating sections. The return path describes the
//! inside of a vessel and shares its rim with the outside.
use super::*;
mod rim;
use rim::Bend;

pub(crate) fn loft(
    levels: &[[Length; 3]],
    centers: &[[Length; 2]],
    outline: &[[Length; 2]],
    fair: bool,
    shape: Option<[u8; 2]>,
    setback: Option<Length>,
    bridge: Option<[Length; 2]>,
) -> Result<Route> {
    if !(2..=crate::turn::MAX_POINTS).contains(&levels.len()) {
        return Err("loft needs 2 to 64 levels".into());
    }
    let crown = shape.map(Crown::new).transpose()?;
    let (corners, area) = if let Some(c) = crown {
        if !outline.is_empty() {
            return Err("crown needs numeric loft levels without an outline".into());
        }
        (vec![], c.area)
    } else if outline.is_empty() {
        (vec![], PI / 4.)
    } else {
        let (_, p, a, _) = polygon(outline)?;
        (p, a)
    };
    let mut v = vec![];
    let mut extent = 0_f64;
    for &[w, h, z] in levels {
        let [x, y] = dimensions([w, h])?;
        extent = extent.max(x * 0.5);
        v.push([x, y, z.mm()]);
    }
    let last = v.len() - 1;
    let rim = v
        .windows(2)
        .position(|p| p[0][2] >= p[1][2])
        .unwrap_or(last);
    if rim == 0 {
        return Err("loft must start with rising levels".into());
    }
    // A horizontal translation that varies linearly over a span preserves
    // each section area, hence its integrated volume. Hollow levels use
    // the common axis required by the nesting check below.
    let mut centers: Vec<_> = centers.iter().map(|c| c.map(Length::mm)).collect();
    if !centers.is_empty() {
        if centers.len() != levels.len() || rim != last {
            return Err("centers requires one XY pair per strictly rising solid level".into());
        }
        for (level, xy) in v.iter().zip(&centers) {
            extent = extent.max(xy[0].abs() + level[0] / 2.);
        }
    }
    if setback.is_some() && (!fair || !corners.is_empty()) {
        return Err("rim needs fair(yes) and numeric levels with ellipse or crown".into());
    }
    if (rim < last || setback.is_some()) && shape.is_some_and(|[a, b]| a != b) {
        return Err("a rim or cavity needs a symmetric crown".into());
    }
    let r = setback
        .map(|l| l.positive("rim"))
        .transpose()?
        .unwrap_or_default()
        .mm();
    let mut gap = f64::INFINITY;
    if rim < last {
        if v[rim][2] != v[rim + 1][2]
            || v[rim + 1..].windows(2).any(|p| p[0][2] <= p[1][2])
            || v[last][2] < v[0][2]
        {
            return Err(
                "step inward at the same rim height, then descend to or above the base".into(),
            );
        }
        // Independent axis scaling preserves nesting for sections whose
        // quadrants are monotone away from the two axes.
        for (&a, &b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
            if [a, b]
                .iter()
                .any(|p| p[0] * (b[1] - a[1]) < -1e-10 || p[1] * (a[0] - b[0]) < -1e-10)
            {
                return Err("a hollow loft requires a quadrant-monotone outline".into());
            }
        }
        // Between any two height breaks both clearances are linear.
        let size = |side: &[Point], z: f64| -> Pair {
            let [a, b] = side
                .windows(2)
                .find(|p| p[0][2].min(p[1][2]) <= z && z <= p[0][2].max(p[1][2]))
                .unwrap()
            else {
                unreachable!()
            };
            std::array::from_fn(|i| a[i] + (b[i] - a[i]) * (z - a[2]) / (b[2] - a[2]))
        };
        if last == rim + 1 {
            return Err("hollow loft needs an inner wall below the rim".into());
        }
        if !fair {
            for &[_, _, z] in &v {
                if z >= v[last][2] {
                    let a = size(&v[..=rim], z);
                    let b = size(&v[rim + 1..], z);
                    gap = gap.min(a[0] - b[0]).min(a[1] - b[1]);
                    if gap <= 0. {
                        return Err("loft cavity touches or crosses the outside".into());
                    }
                }
            }
        }
    }
    let curves = if let Some(span) = bridge {
        if !fair || rim != last || setback.is_some() {
            return Err("bridge needs fair(yes) on rising levels without rim".into());
        }
        let i = levels
            .windows(2)
            .position(|w| [w[0][2], w[1][2]] == span)
            .filter(|&i| i > 0 && i + 1 < last)
            .ok_or(
                "bridge needs the heights of adjacent internal levels with a level on either side",
            )?;
        Cubic::bridged(&v, &centers, i)?
    } else if fair && (rim < last || r > 0.) {
        let (walls, clearance) = rim::walls(&mut v, &mut centers, rim, r)?;
        gap = clearance;
        walls
    } else if fair {
        Cubic::through(&v, &centers)
    } else {
        vec![]
    };
    for c in &curves {
        for &[w, _, x, _] in &c.0 {
            extent = extent.max(x.abs() + w / 2.);
        }
    }
    let volume = area
        * v.windows(2)
            .enumerate()
            .map(|(i, s)| {
                let [w, h, z] = s[0];
                let [x, y, t] = s[1];
                if let Some(c) = curves.get(i) {
                    return (t - z) * c.mean_area();
                }
                (t - z) * (2. * w * h + w * y + x * h + 2. * x * y) / 6.
            })
            .sum::<f64>();
    let sizes = [0, v.len() - 1].map(|i| [v[i][0], v[i][1]]);
    Ok(Route {
        spline: None,
        rolled: false,
        planar_caps: false,
        grid: None,
        pockets: Box::default(),
        crown,
        curves,
        source: Source::Levels(v),
        centers,
        guide: [1., 0., 0.],
        sizes,
        corners,
        core: 0.,
        wall_gap: if rim < last { 0.5 * gap } else { 0. },
        volume,
        extent,
    })
}

// Each row stores two coordinates or dimensions and the center X and Y. Limit both
// adjoining handles to their data interval. A local extremum has a
// horizontal tangent. Derivatives are per mm of height, even when
// adjacent levels are unevenly spaced.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Cubic(pub(super) [[f64; 4]; 4], pub(super) Bend);
impl Cubic {
    pub(super) fn through(levels: &[Point], centers: &[Pair]) -> Vec<Self> {
        Self::rails(levels, centers, None)
    }

    // Use the endpoint derivatives of the two independent lofts. The
    // adjoining Bezier handles scale with the local span length, so the
    // same tangent in physical Z survives unequal station spacing.
    fn bridged(levels: &[Point], centers: &[Pair], i: usize) -> Result<Vec<Self>> {
        let spans = Self::rails(levels, centers, Some(i));
        let [a, b, c, d] = spans[i].0;
        for k in 0..4 {
            let range = a[k].min(d[k]) - 1e-10..=a[k].max(d[k]) + 1e-10;
            if !range.contains(&b[k]) || !range.contains(&c[k]) {
                return Err("bridge tangent leaves the endpoint range. Shorten the bridge or ease the neighboring slopes".into());
            }
        }
        Ok(spans)
    }

    fn rails(levels: &[Point], centers: &[Pair], bridge: Option<usize>) -> Vec<Self> {
        let row = |i: usize| {
            let [w, h, _] = levels[i];
            let [x, y] = centers.get(i).copied().unwrap_or_default();
            [w, h, x, y]
        };
        let dz = |i: usize| levels[i + 1][2] - levels[i][2];
        let slope = |i: usize, k: usize| (row(i + 1)[k] - row(i)[k]) / dz(i);
        let tangent = |i: usize, k: usize| {
            if i == 0 || dz(i - 1) == 0. || bridge == Some(i - 1) {
                return slope(i, k);
            }
            if i + 1 == levels.len() || dz(i) == 0. || bridge == Some(i) {
                return slope(i - 1, k);
            }
            let (left, right) = (slope(i - 1, k), slope(i, k));
            if left * right <= 0. {
                0.
            } else {
                2. * left * right / (left + right)
            }
        };
        (0..levels.len().saturating_sub(1))
            .map(|i| {
                let handle = |j: usize, d: f64| {
                    std::array::from_fn(|k| row(j)[k] + d * dz(i) * tangent(j, k) / 3.)
                };
                Self(
                    [row(i), handle(i, 1.), handle(i + 1, -1.), row(i + 1)],
                    Bend::Straight,
                )
            })
            .collect()
    }
    pub(super) fn at(&self, u: f64) -> [f64; 4] {
        let [a, b, c, d] = self.0;
        let v = 1. - u;
        std::array::from_fn(|i| {
            a[i] * v * v * v + 3. * u * v * (b[i] * v + c[i] * u) + d[i] * u * u * u
        })
    }
    pub(super) fn derivative(&self, u: f64) -> [f64; 4] {
        let [a, b, c, d] = self.0;
        std::array::from_fn(|k| {
            3. * ((b[k] - a[k]) * (1. - u).powi(2)
                + 2. * u * (1. - u) * (c[k] - b[k])
                + u * u * (d[k] - c[k]))
        })
    }
    // A short shoulder can meet the chord target while turning fast
    // enough for a false crease. Refine when a rail turns over 14°.
    pub(super) fn turns_sharply(&self, u: f64, h: f64, dz: f64, ring: &[Pair]) -> bool {
        let ends = [u, u + h].map(|t| self.derivative(t));
        ring.iter().any(|&[x, y]| {
            let [a, b] = ends.map(|[w, d, dx, dy]| [dx + x * w * 0.5, dy + y * d * 0.5, dz]);
            dot(a, b) < 0.97 * norm(a) * norm(b)
        })
    }
    pub(super) fn turns_into_rim(&self) -> bool {
        self.1 != Bend::Straight
    }
    fn mean_area(&self) -> f64 {
        let product = self.product(self, |a, b| a[0] * b[1]);
        if self.1 == Bend::Straight {
            return product.iter().sum::<f64>() / 7.;
        }
        // Integrate w*h against the quadratic Bernstein derivative of
        // the height. Integral of B_i^6 B_j^2 = C(6,i) C(2,j) / (9 C(8,i+j)).
        let k = self.1.height(if self.1 == Bend::Outer { 0. } else { 1. }).1;
        product
            .into_iter()
            .enumerate()
            .map(|(i, v)| {
                let j = if self.1 == Bend::Outer { i } else { 6 - i };
                let a = (8 - j) as f64;
                v * (k * a * (a - 1.) + 2. * (3. - k) * (a - 1.) * (j + 1) as f64) / 504.
            })
            .sum()
    }
    pub(super) fn product(
        &self,
        other: &Self,
        combine: impl Fn([f64; 4], [f64; 4]) -> f64,
    ) -> [f64; 7] {
        // The product of two cubic Bernstein basis functions integrates
        // to C(3,i) C(3,j) / (7 C(6,i+j)) over the unit interval.
        let m = [1., 3., 3., 1.];
        let n = [1., 6., 15., 20., 15., 6., 1.];
        let mut coefficients = [0.; 7];
        for i in 0..4 {
            for j in 0..4 {
                coefficients[i + j] += combine(self.0[i], other.0[j]) * m[i] * m[j] / n[i + j];
            }
        }
        coefficients
    }
}

impl Route {
    /// Setback of a tangent lip along the loft axes, in millimetres.
    pub fn rim(&self) -> Option<f64> {
        let Source::Levels(v) = &self.source else {
            return None;
        };
        self.curves
            .iter()
            .position(Cubic::turns_into_rim)
            .map(|i| v[i + 1][2] - v[i][2])
    }
    // Different station spacings can bias a smooth highlight at a neck.
    // Use the exact tangent of the ellipse and its longitudinal derivative.
    // Caps, authored polygon edges and flat shading retain their own groups.
    pub(crate) fn shade_loft(&self, points: &[Point], normals: &mut [Point], limit: f64) {
        if let Source::Sections(rows) = &self.source {
            if self.is_fair() && !self.rolled && limit < 1. {
                if self.is_spline() {
                    self.shade_spline(rows, points, normals, limit)
                } else {
                    self.shade_rails(rows, points, normals, limit)
                }
            }
            return;
        }
        if !self.is_fair() || !self.corners.is_empty() || limit == 1. {
            return;
        }
        let Source::Levels(levels) = &self.source else {
            return;
        };
        let top = levels
            .windows(2)
            .position(|q| q[0][2] == q[1][2])
            .unwrap_or(levels.len() - 1);
        for (&[x, y, z], n) in points.iter().zip(normals) {
            if n[2].abs() > 1. - 1e-12 {
                continue;
            }
            // On concentric returns the radial component of the wall
            // normal distinguishes the two branches at a given height.
            let i = if top + 1 < levels.len() && n[0] * x + n[1] * y < 0. {
                top + levels[top + 1..]
                    .partition_point(|p| p[2] > z)
                    .max(1)
                    .min(levels.len() - top - 2)
            } else {
                levels[..=top]
                    .partition_point(|p| p[2] < z)
                    .saturating_sub(1)
                    .min(top - 1)
            };
            let dz = levels[i + 1][2] - levels[i][2];
            let curve = &self.curves[i];
            let u = curve.1.parameter((z - levels[i][2]) / dz);
            let dz = dz * curve.1.height(u).1;
            let [w, h, cx, cy] = curve.at(u);
            let [dw, dh, dx, dy] = curve.derivative(u);
            let (p, q) = ((x - cx) / w, (y - cy) / h);
            let [gx, gy] = self.crown.map_or([p, q], |c| c.normal([2. * p, 2. * q]));
            let target = unit([
                gx / w * dz,
                gy / h * dz,
                -gx / w * (dx + p * dw) - gy / h * (dy + q * dh),
            ]);
            // On a smooth crown every interior join shares a tangent.
            // A coarse triangle can point far away from the exact normal.
            if self.crown.is_some() || curve.turns_into_rim() || dot(target, *n) > limit {
                *n = target;
            }
        }
    }

    // Bernstein controls for a rail restricted to part of a single span.
    pub(super) fn rail_span(
        &self,
        rows: &[Vec<Point>],
        p: usize,
        j: usize,
        lo: f64,
        hi: f64,
    ) -> [Pair; 4] {
        let z = |i: usize| rows[i][0][2];
        let dz = z(p + 1) - z(p);
        let a = (lo - z(p)) / dz;
        let b = (hi - z(p)) / dz;
        let h = (b - a) / 3.;
        let pole = |u: f64, t: f64| {
            if self.is_fair() {
                let c = &self.curves[j * self.spans() + p];
                let (v, d) = (c.at(u), c.derivative(u));
                [v[0] + t * d[0], v[1] + t * d[1]]
            } else {
                let [x, y, _] = sections::station(rows, p as f64 + u + t, j);
                [x, y]
            }
        };
        [pole(a, 0.), pole(a, h), pole(b, -h), pole(b, 0.)]
    }

    // Certify an annulus at every shared elevation, including between
    // mismatched stations. Positive turns at every corner keep each
    // connecting quad convex, so neither side can cross the other.
    pub(super) fn wall_clearance(&self, rim: usize) -> Result<f64> {
        let mut gap = f64::INFINITY;
        let Source::Sections(rows) = &self.source else {
            unreachable!()
        };
        let z = |i: usize| rows[i][0][2];
        let n = rows[0].len();
        for i in 0..rim {
            for k in rim + 1..self.spans() {
                let lo = z(i).max(z(k + 1));
                let hi = z(i + 1).min(z(k));
                if hi <= lo {
                    continue;
                }
                let rail = |p, j| self.rail_span(rows, p, j, lo, hi);
                for j in 0..n {
                    let l = (j + 1) % n;
                    let corners = [rail(i, j), rail(i, l), rail(k, l), rail(k, j)];
                    let edges: [Cubic; 4] = std::array::from_fn(|e| {
                        Cubic(
                            std::array::from_fn(|p| {
                                let [x, y] = corners[e][p];
                                let [u, v] = corners[(e + 1) % 4][p];
                                [u - x, v - y, 0., 0.]
                            }),
                            Bend::Straight,
                        )
                    });
                    for (m, a) in edges.iter().enumerate() {
                        let b = &edges[(m + 1) % 4];
                        let area = a
                            .product(b, |[x, y, ..], [u, v, ..]| x * v - y * u)
                            .into_iter()
                            .fold(f64::INFINITY, f64::min);
                        // Split along 0–2. Across either triangle a linear
                        // 0-to-1 wall coordinate has slope 1 / altitude.
                        // Bound that altitude with the farthest pole.
                        if m % 2 == 0 {
                            let span = a.0.iter().map(|[x, y, ..]| x.hypot(*y)).fold(0., f64::max);
                            gap = gap.min(area / span);
                        }
                        if area <= 1e-10 {
                            return Err(format!("cannot certify loft wall near edge {} between {lo} and {hi} mm. Align seams or widen the wall",j+1));
                        }
                    }
                }
            }
        }
        Ok(gap)
    }
    // Recover the longitudinal tangent from the original cubic, including
    // points between rails along a trimmed rim. Interpolate transverse
    // directions only at smooth joins. Keep the cap and cutter normals.
    fn shade_rails(
        &self,
        rows: &[Vec<Point>],
        points: &[Point],
        normals: &mut [Point],
        limit: f64,
    ) {
        let [dx, dy] = self.pockets.first().map_or([0., 0.], |p| {
            let [c, s] = p.right;
            let h = p.lift.unwrap_or(0.);
            [s * h, -c * h]
        });
        let count = rows[0].len();
        let rim = rows.windows(2).position(|w| w[0][0][2] == w[1][0][2]);
        let outer = &rows[..=rim.unwrap_or(rows.len() - 1)];
        let mut hint = 0;
        for (&[x, y, z], n) in points.iter().zip(normals) {
            if n[2].abs() > 1. - 1e-12 {
                continue;
            }
            let outer_span = outer
                .partition_point(|row| row[0][2] < z)
                .saturating_sub(1)
                .min(outer.len() - 2);
            let inner_span = rim.map(|r| {
                (r + rows[r + 1..].partition_point(|row| row[0][2] > z).max(1)).min(rows.len() - 2)
            });
            'wall: for i in std::iter::once(outer_span).chain(inner_span) {
                let dz = rows[i + 1][0][2] - rows[i][0][2];
                let u = (z - rows[i][0][2]) / dz;
                if !(-1e-8..=1. + 1e-8).contains(&u) {
                    continue;
                }
                let rail = |j: usize| &self.curves[j % count * self.spans() + i];
                let at = |j| {
                    let [a, b, ..] = rail(j).at(u);
                    [a, b, z]
                };
                let mut start = at(hint);
                for step in 0..count {
                    let j = hint + step;
                    let end = at(j + 1);
                    let edge = sub(end, start);
                    let p = sub([x - dx, y - dy, z], start);
                    start = end;
                    let t = (dot(edge, p) / dot(edge, edge)).clamp(0., 1.);
                    if (p[0] - t * edge[0]).abs().max((p[1] - t * edge[1]).abs()) > 1e-7 {
                        continue;
                    }
                    let mix = |a, b| a + (b - a) * t;
                    let dir = unit(edge);
                    let transverse = |k| {
                        let near = unit(sub(at(k + 1), at(k)));
                        if dot(near, dir) > limit {
                            unit(std::array::from_fn(|i| dir[i] + near[i]))
                        } else {
                            dir
                        }
                    };
                    let [a, b] = [j + count - 1, j + 1].map(transverse);
                    let [v, w] = [j, j + 1].map(|k| rail(k).derivative(u));
                    let target = unit(cross(
                        [mix(a[0], b[0]), mix(a[1], b[1]), 0.],
                        [mix(v[0], w[0]), mix(v[1], w[1]), dz],
                    ));
                    if dot(*n, target) > limit.max(0.8) {
                        *n = target;
                        hint = j % count;
                        break 'wall;
                    }
                }
            }
        }
    }
}
