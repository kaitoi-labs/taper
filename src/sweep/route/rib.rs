//! Seat a strip on the evaluated wall, independent of display tessellation.
//! The same two layers feed sheet validation, STEP and every mesh export.
use super::*;
use crate::{design::Rib, eval::Solid, sweep::sheet::Sheet};

pub(crate) enum Wall<'a> {
    Round(f64),
    Loft(&'a Route, &'a [Point]),
}

// Position and tangent in the same section parameterization as the loft.
fn section(crown: Option<Crown>, angle: f64) -> [Pair; 2] {
    let Some(c) = crown else {
        let (s, c) = angle.to_radians().sin_cos();
        return [[c, s], [-s, c]];
    };
    let q = angle.rem_euclid(360.) / 90.;
    let t = q.fract();
    let [a, b, c, d] = c.quadrant(q as usize % 4);
    let mix = |x: Pair, y: Pair| std::array::from_fn(|k| x[k] + (y[k] - x[k]) * t);
    let mid = mix(b, c);
    let (p, r) = (mix(mix(a, b), mid), mix(mid, mix(c, d)));
    [mix(p, r), [r[0] - p[0], r[1] - p[1]]]
}

impl Wall<'_> {
    pub(crate) fn sample(&self, angle: f64, z: f64) -> [Point; 2] {
        let [p, n, _, _] = self.differential(angle, z);
        [p, n]
    }
    // Tangent units here are mm per degree and mm per unit rise.
    pub(crate) fn differential(&self, angle: f64, z: f64) -> [Point; 4] {
        let (r, levels) = match *self {
            Self::Round(radius) => {
                let [[x, y], _] = section(None, angle);
                let d = radius.to_radians();
                return [
                    [radius * x, radius * y, z],
                    [x, y, 0.],
                    [-d * y, d * x, 0.],
                    [0., 0., 1.],
                ];
            }
            Self::Loft(r, levels) => (r, levels),
        };
        let i = levels
            .partition_point(|p| p[2] < z)
            .saturating_sub(1)
            .min(levels.len() - 2);
        let dz = levels[i + 1][2] - levels[i][2];
        let u = ((z - levels[i][2]) / dz).clamp(0., 1.);
        let frame = r.frame(i as f64 + u);
        let [p, t] = section(r.crown, angle);
        let tangent = [frame[1][0] * t[0], frame[2][1] * t[1], 0.];
        let rail = if let Some(c) = r.curves.get(i) {
            let [dw, dh, dx, dy] = c.derivative(u);
            [dx + dw * p[0] * 0.5, dy + dh * p[1] * 0.5, dz]
        } else {
            sub(
                Route::point(r.frame((i + 1) as f64), p),
                Route::point(r.frame(i as f64), p),
            )
        };
        // The de Casteljau tangent above is one third of a cubic
        // derivative, with one quadrant per 90 degrees.
        let scale = if r.crown.is_some() {
            1. / 30.
        } else {
            1f64.to_radians()
        };
        [
            Route::point(frame, p),
            unit(cross(tangent, rail)),
            tangent.map(|v| v * scale),
            rail.map(|v| v / dz),
        ]
    }
}

pub(crate) fn wall(host: &Solid) -> Result<(Wall<'_>, f64, f64, f64)> {
    Ok(match host {
        Solid::Cylinder { radius, height } => (Wall::Round(*radius), 0., *height, *radius),
        Solid::Route(r) if r.corners.is_empty() => {
            let Source::Levels(v) = &r.source else {
                return Err("surface detail needs numeric loft levels".into());
            };
            if v.windows(2).any(|p| p[1][2] <= p[0][2])
                || r.curves.iter().any(|c| c.turns_into_rim())
            {
                return Err(
                    "surface detail needs a strictly rising solid loft without rolled rims".into(),
                );
            }
            if v.len() > 2 && !r.is_fair() {
                return Err(
                    "use fair(yes) on a surface detail host with more than two levels".into(),
                );
            }
            let radius = v
                .iter()
                .map(|p| 0.5 * p[0].min(p[1]))
                .fold(f64::INFINITY, f64::min);
            (Wall::Loft(r, v), v[0][2], v[v.len() - 1][2], radius)
        }
        _ => {
            return Err("surface detail needs a cylinder or a numeric ellipse or crown loft".into())
        }
    })
}

pub(crate) fn build(host: &Solid, plan: &Rib, budget: &mut usize) -> Result<Vec<Sheet>> {
    plan.rise.positive("rib rise")?;
    let embed = plan.embed.positive("rib embed")?.mm();
    use crate::design::RibEdge;
    let (count, pitch) = plan.repeat.unwrap_or((1, Length::default()));
    let trace = &plan.trace;
    if !(2..=32).contains(&trace.len()) {
        return Err("rib needs 2 to 32 points".into());
    }
    let end = trace[trace.len() - 1];
    let turn = i64::from(end.0) - i64::from(trace[0].0);
    let xy = |&(a, z): &(i32, Length)| [f64::from(a) / 1000., z.mm()];
    let (cols, closed, height): (Vec<[Pair; 2]>, _, _) = match &plan.edge {
        RibEdge::Width(w) => {
            let width = w.positive("rib width")?.mm();
            if trace.windows(2).any(|p| p[0].0 >= p[1].0) {
                return Err("use increasing angles with rib width".into());
            }
            if turn > 360_000 || (turn == 360_000 && end.1 != trace[0].1) {
                return Err(
                    "rib spans at most 360deg. A complete turn needs matching end heights".into(),
                );
            }
            (
                trace
                    .iter()
                    .map(xy)
                    .map(|[a, z]| [[a, z], [a, z + width]])
                    .collect(),
                turn == 360_000,
                width,
            )
        }
        RibEdge::Opposite(other) => {
            if trace.len() != other.len() {
                return Err("match the number of points on the two rib edges".into());
            }
            let pairs: Vec<_> = trace
                .iter()
                .zip(other)
                .map(|(a, b)| [xy(a), xy(b)])
                .collect();
            let range = |k: usize| {
                let vals = pairs.iter().flatten().map(|p| p[k]);
                vals.clone().fold(f64::NEG_INFINITY, f64::max) - vals.fold(f64::INFINITY, f64::min)
            };
            if range(0) >= 360. {
                return Err("keep a shaped rib under one turn".into());
            }
            let height = range(1);
            for p in pairs.windows(2) {
                let [a, d] = p[0];
                let [b, c] = p[1];
                let v = |x: Pair, y: Pair| [y[0] - x[0], y[1] - x[1]];
                for t in [v(a, b), v(d, c)] {
                    if det(t, v(a, d)) <= 0. || det(t, v(b, c)) <= 0. {
                        return Err("keep the opposite rib edge on the left, without folds".into());
                    }
                }
            }
            (pairs, false, height)
        }
    };
    if !(1..=64).contains(&count) || (plan.repeat.is_some() && pitch.mm() <= height + 1e-9) {
        return Err("rib repeat needs 1 to 64 copies and a pitch greater than the rib width or shaped height".into());
    }
    let (wall, low, high, radius) = wall(host)?;
    if embed >= radius {
        return Err("reduce rib embed below the smallest host radius".into());
    }
    (0..count)
        .map(|j| {
            let mut copy = cols.clone();
            for p in copy.iter_mut().flatten() {
                p[1] += f64::from(j) * pitch.mm();
                if p[1] < low - 1e-9 || p[1] > high + 1e-9 {
                    return Err(format!(
                        "rib copy {} exceeds the local host range {low}..{high}mm including width",
                        j + 1
                    ));
                }
            }
            sample(&wall, copy, plan, closed, budget)
        })
        .collect()
}

// Keep every authored corner and refine whole rows or columns so that even
// neighboring cells of very different curvature share a watertight edge.
fn sample(
    wall: &Wall,
    mut cols: Vec<[Pair; 2]>,
    plan: &Rib,
    closed: bool,
    budget: &mut usize,
) -> Result<Sheet> {
    let offsets = [plan.rise.mm(), -plan.embed.mm()];
    let mut rows = vec![0., 1.];
    let mix = |[a, b]: [Pair; 2], t: f64| std::array::from_fn(|k| a[k] + t * (b[k] - a[k]));
    let tol = 0.03_f64.min(offsets[0] * 0.25).min(-offsets[1] * 0.25);
    let pair = |[a, z]: Pair| {
        let [p, n] = wall.sample(a, z);
        offsets.map(|d| std::array::from_fn(|k| p[k] + d * n[k]))
    };
    // Check both sides, including the interior of every crossed loft
    // span. Just checking the midpoint can skip a whole narrow shoulder.
    let bends = |a: Pair, b: Pair| {
        if (b[0] - a[0]).abs() > 12. {
            return true;
        }
        let (left, right) = (pair(a), pair(b));
        let deviates = |t: f64| {
            let m = pair(mix([a, b], t));
            (0..2).any(|i| {
                norm(std::array::from_fn(|k| {
                    left[i][k] + (right[i][k] - left[i][k]) * t - m[i][k]
                })) > tol
            })
        };
        if deviates(0.5) {
            return true;
        }
        let Wall::Loft(_, levels) = wall else {
            return false;
        };
        let (lo, hi) = (a[1].min(b[1]), a[1].max(b[1]));
        if hi == lo {
            return false;
        }
        let mut prev = 0.;
        for z in levels
            .iter()
            .map(|p| p[2])
            .filter(|&z| z > lo && z < hi)
            .chain([hi])
        {
            let next = (z - lo) / (hi - lo);
            for f in [0.25, 0.5, 0.75, 1.] {
                let t = prev + f * (next - prev);
                if t < 1. && t != 0.5 && deviates(if b[1] > a[1] { t } else { 1. - t }) {
                    return true;
                }
            }
            prev = next;
        }
        false
    };
    for _ in 0..14 {
        if cols.len() > 257 || rows.len() > 64 || cols.len() * rows.len() > *budget {
            return Err("rib sampling limit. Shorten the trace or reduce the pattern".into());
        }
        let mut next_cols = vec![cols[0]];
        for p in cols.windows(2) {
            let [a, b] = [p[0], p[1]];
            if rows.iter().any(|&v| bends(mix(a, v), mix(b, v))) {
                next_cols.push(std::array::from_fn(|k| mix([a[k], b[k]], 0.5)));
            }
            next_cols.push(b);
        }
        let mut next_rows = vec![0.];
        for p in rows.windows(2) {
            let mid = (p[0] + p[1]) * 0.5;
            if next_cols.iter().any(|&c| bends(mix(c, p[0]), mix(c, p[1]))) {
                next_rows.push(mid);
            }
            next_rows.push(p[1]);
        }
        if rows.len() == next_rows.len() && cols.len() == next_cols.len() {
            if closed {
                cols.pop();
            }
            let size = cols.len() * rows.len();
            *budget -= size;
            let mut points = vec![[0.; 3]; size * 2];
            for (j, &v) in rows.iter().enumerate() {
                for (i, &c) in cols.iter().enumerate() {
                    let k = j * cols.len() + i;
                    [points[k], points[k + size]] = pair(mix(c, v));
                }
            }
            return Sheet::strip(cols.len(), rows.len(), closed, plan, points);
        }
        rows = next_rows;
        cols = next_cols;
    }
    Err("rib did not converge. Use a gentler bend or a shorter trace".into())
}
