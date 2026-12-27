//! Interpolate smooth spans at Chebyshev nodes. Refine the whole
//! family together so corresponding surface control points share knots.
use super::*;
use crate::mesh::{dot, sub};
type P = Point;
fn choose(n: usize, k: usize) -> f64 {
    (1..=k).fold(1., |v, i| v * (n + 1 - i) as f64 / i as f64)
}
fn weight(n: usize, j: usize, t: f64) -> f64 {
    choose(n, j) * (1. - t).powi((n - j) as i32) * t.powi(j as i32)
}
fn solve(n: usize, at: &impl Fn(f64) -> P) -> Vec<P> {
    interpolate(n, |t, row| row.extend(at(t)))
        .iter()
        .map(|v| [v[n + 1], v[n + 2], v[n + 3]])
        .collect()
}
fn node(i: usize, n: usize) -> f64 {
    (1. - (std::f64::consts::PI * i as f64 / n as f64).cos()) * 0.5
}

/// Fit the longitudinal curves together, then interpolate the circular
/// section across their shared control columns in one solve.
pub(super) fn round_net(at: impl Fn(f64, f64) -> P) -> Result<Vec<Vec<P>>> {
    let mut rows = controls::<{ DEG + 1 }>(|i, t| at(t, node(i, DEG)))?.into_iter();
    let net = interpolate(DEG, |_, row| {
        row.extend(rows.next().unwrap().into_iter().flatten())
    });
    Ok(net
        .into_iter()
        .map(|row| row[DEG + 1..].as_chunks::<3>().0.to_vec())
        .collect())
}
/// Interpolate all columns of a control net in a single elimination.
pub(super) fn interpolate(n: usize, mut append: impl FnMut(f64, &mut Vec<f64>)) -> Vec<Vec<f64>> {
    let mut mat = vec![vec![0.; n + 1]; n + 1];
    for (i, row) in mat.iter_mut().enumerate() {
        let t = node(i, n);
        for (j, a) in row[..=n].iter_mut().enumerate() {
            *a = weight(n, j, t);
        }
        append(t, row);
    }
    for k in 0..=n {
        let pivot = (k..=n)
            .max_by(|&i, &j| mat[i][k].abs().total_cmp(&mat[j][k].abs()))
            .unwrap();
        mat.swap(k, pivot);
        let a = mat[k][k];
        for x in &mut mat[k] {
            *x /= a;
        }
        let row = mat[k].clone();
        for (i, v) in mat.iter_mut().enumerate() {
            if i != k {
                let b = v[k];
                for (x, u) in v.iter_mut().zip(&row) {
                    *x -= b * u;
                }
            }
        }
    }
    mat
}
pub(super) const DEG: usize = 9;
pub(super) fn controls<const K: usize>(at: impl Fn(usize, f64) -> P) -> crate::Result<[Vec<P>; K]> {
    fit(&at, &[DEG]).map(|(_, p, _)| p)
}
/// In the editing layout also test the intermediate degrees. Keep
/// the original fitting tolerance and paired boundary curves.
pub(super) fn wire(
    grouped: bool,
    at: impl Fn(usize, f64) -> P,
) -> crate::Result<(usize, [Vec<P>; 3], f64)> {
    fit(
        &at,
        if grouped {
            &[3, 4, 5, 6, 7, 8, DEG]
        } else {
            &[5, 6, DEG]
        },
    )
}
fn fit<const K: usize>(
    at: &impl Fn(usize, f64) -> P,
    degrees: &[usize],
) -> crate::Result<(usize, [Vec<P>; K], f64)> {
    for depth in 0..=6 {
        let count = 1 << depth;
        for &n in degrees {
            let mut sets = std::array::from_fn(|_| Vec::new());
            let mut pass = true;
            let mut worst = 0.0_f64;
            'spans: for (k, points) in sets.iter_mut().enumerate() {
                for j in 0..count {
                    let f = |t| at(k, (j as f64 + t) / count as f64);
                    let poles = solve(n, &f);
                    for i in 1..32 {
                        let t = i as f64 / 32.;
                        let approx = std::array::from_fn(|d| {
                            poles
                                .iter()
                                .enumerate()
                                .map(|(i, v)| weight(n, i, t) * v[d])
                                .sum::<f64>()
                        });
                        let e = sub(approx, f(t));
                        worst = worst.max(dot(e, e));
                        if worst > 1e-16 {
                            pass = false;
                            break 'spans;
                        }
                    }
                    points.extend_from_slice(&poles[usize::from(j > 0)..]);
                }
            }
            if pass {
                return Ok((n, sets, 1e-8 - worst.sqrt()));
            }
        }
    }
    Err("STEP spline fit exceeded the subdivision budget".into())
}
pub(super) fn knots(poles: usize) -> (usize, String, String) {
    knots_for(poles, DEG)
}
pub(super) fn knots_for(poles: usize, degree: usize) -> (usize, String, String) {
    if poles == 2 || (poles == 4 && degree != 1) {
        return (poles - 1, format!("{poles},{poles}"), "0.,1.".into());
    }
    let n = (poles - 1) / degree;
    let mult = (0..=n)
        .map(|i| (degree + usize::from(i == 0 || i == n)).to_string())
        .collect::<Vec<_>>()
        .join(",");
    let vals = (0..=n)
        .map(|i| format!("{i}."))
        .collect::<Vec<_>>()
        .join(",");
    (degree, mult, vals)
}

pub(super) type Basis = (usize, String, String);

/// Inserting a missing knot at a uniform Bezier join recovers the
/// midpoint of its two handles. The Bernstein weights sum to one, so
/// the largest movement bounds the change everywhere on the span.
/// Split the correction between the recovered join and its handles.
/// Cubic or higher spans have distinct handles at either end.
pub(super) fn wire_basis(axes: &mut [Vec<P>; 3], degree: usize, room: f64) -> Basis {
    let n = axes[0].len();
    let mut basis = knots_for(n, degree);
    if room <= 0. || n <= degree + 1 {
        return basis;
    }
    let mut mult = vec![degree; (n - 1) / degree + 1];
    mult[0] += 1;
    *mult.last_mut().unwrap() += 1;
    for i in (degree..n - 1).step_by(degree) {
        let shift = axes
            .each_ref()
            .map(|p| std::array::from_fn(|k| (2. * p[i][k] - p[i - 1][k] - p[i + 1][k]) * 0.25));
        if shift.iter().all(|&e| dot(e, e) <= room * room) {
            for (p, delta) in axes.iter_mut().zip(shift) {
                for j in [i - 1, i + 1] {
                    for (x, d) in p[j].iter_mut().zip(delta) {
                        *x += d;
                    }
                }
            }
            mult[i / degree] -= 1;
        }
    }
    for p in axes {
        let mut index = 0usize;
        p.retain(|_| {
            let i = index;
            index += 1;
            !i.is_multiple_of(degree) || mult[i / degree] >= degree
        });
    }
    basis.1 = mult
        .iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(",");
    basis
}
