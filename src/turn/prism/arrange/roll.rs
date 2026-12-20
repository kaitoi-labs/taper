//! Constant-radius rolling of both end rims on a simple, possibly concave section.
use super::*;

struct Rim {
    p: Vec<V>,
    offsets: Vec<V>,
    inset: Vec<V>,
    reach: f64,
    limit: Option<(f64, usize)>,
}
fn rim(heights: [Length; 2], outline: &[[Length; 2]], r: f64) -> Result<Rim> {
    let stock = Tool::new(
        "roll",
        Role::Stock,
        heights.map(Length::mm),
        outline.iter().map(|p| p.map(Length::mm)).collect(),
    )?;
    let p = stock.outline;
    let mut offsets = vec![];
    let mut reach = r;
    for (i, (a, b)) in edges(&p).enumerate() {
        let [u, v] = unit(sub(a, p[(i + p.len() - 1) % p.len()]));
        let [x, y] = unit(sub(b, a));
        let d = 1. + u * x + v * y;
        if d < 1e-8 {
            return Err("roll requires an open angle at each corner".into());
        }
        let delta = [-r * (v + y) / d, r * (u + x) / d];
        reach = reach.max(norm(delta));
        offsets.push(delta);
    }
    let inset: Vec<_> = p
        .iter()
        .zip(&offsets)
        .map(|(q, v)| [q[0] + v[0], q[1] + v[1]])
        .collect();
    // Every intervening edge stays parallel and its length varies
    // linearly. With no reversals, the strips have positive orientation.
    // Their winding is outer minus inner. Simple CCW ends certify nesting.
    let limit = edges(&p)
        .zip(edges(&inset))
        .enumerate()
        .filter_map(|(i, ((a, b), (c, d)))| {
            let ab = sub(b, a);
            let len = norm(ab);
            let end = dot(ab, sub(d, c)) / len;
            (end < 0.001 - EPS).then(|| (r * (len - 0.001) / (len - end), i))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0));
    Ok(Rim {
        p,
        offsets,
        inset,
        reach,
        limit,
    })
}

// Store the resolved radius on the ordinary rolled profile so all deliveries
// and downstream checks see one fixed radius.
pub(crate) fn fit_roll(
    heights: [Length; 2],
    outline: &[[Length; 2]],
    min: Length,
    max: Length,
    chord: Length,
) -> Result<Length> {
    min.positive("minimum roll radius")?;
    if min > max {
        return Err("fitRoll needs minimum <= maximum".into());
    }
    let p = rim(heights, outline, max.mm())?;
    let cap = p.limit.map_or(max.mm(), |(r, _)| r);
    let wall = (heights[1].nm() - heights[0].nm() - 1000) / 2;
    let hi = Length::nanometres(max.nm().min(wall).min((cap * 1e6 + 1e-5).floor() as i64))?;
    let fits = |r| roll(heights, outline, r, chord);
    if hi >= min && fits(hi).is_ok() {
        return Ok(hi);
    }
    // Only a nonlocal pinch or a sampling limit needs a search.
    // Use an absolute micrometre grid so a change to the thickness
    // above a waist does not alter the radius at the waist.
    fits(min).map_err(|e| format!("minimum roll radius does not fit. {e}"))?;
    let mut a = min.nm() / 1000;
    let mut b = (hi.nm() + 999) / 1000;
    while b > a + 1 {
        let mid = (a + b) / 2;
        if fits(Length::nanometres(mid * 1000)?).is_ok() {
            a = mid;
        } else {
            b = mid;
        }
    }
    Length::nanometres((a * 1000).max(min.nm()))
}
// A constant inset translates the two lines at each vertex. Their
// intersection moves along the bisector, by r / cos(turn / 2).
pub(crate) fn roll(
    heights: [Length; 2],
    outline: &[[Length; 2]],
    radius: Length,
    chord: Length,
) -> Result<Vec<Vec<Point>>> {
    let r = radius.positive("roll radius")?.mm();
    let tol = chord.positive("roll chord tolerance")?.mm();
    let Rim {
        p,
        offsets,
        inset,
        reach,
        limit,
    } = rim(heights, outline, r)?;
    let [lo, hi] = heights.map(Length::mm);
    if hi - lo - 2. * r < 0.001 - EPS {
        return Err("roll must leave at least 1 µm of straight wall".into());
    }
    if let Some((max, edge)) = limit {
        let [x, y] = p[edge];
        let um = (1000. * max).floor();
        let hint = if um >= 1. {
            format!("For this edge use at most {um}um or lengthen its straight span")
        } else {
            "Lengthen the edge or smooth the outline".into()
        };
        return Err(format!("roll collapses an edge near ({x}mm,{y}mm). {hint}"));
    }
    if edges(&inset).map(|(a, b)| cross(a, b)).sum::<f64>() <= 0. {
        return Err("roll collapses the inset. Reduce the radius or smooth the outline".into());
    }
    Tool::new("roll inset", Role::Stock, [lo, hi], inset)?;
    let n = ((TAU / 8.) / (1. - tol / reach).max(0.).acos()).ceil() as usize;
    if !(1..=31).contains(&n) {
        return Err("roll needs more than 31 steps per end. Increase the chord tolerance".into());
    }
    let row = |i: usize, upper: bool| {
        let (s, c) = if i == n {
            (1., 0.)
        } else {
            (i as f64 * (TAU / 4.) / n as f64).sin_cos()
        };
        let z = if upper {
            hi - r * (1. - c)
        } else {
            lo + r * (1. - c)
        };
        p.iter()
            .zip(&offsets)
            .map(|(q, v)| [q[0] + v[0] * (1. - s), q[1] + v[1] * (1. - s), z])
            .collect()
    };
    Ok((0..=n)
        .map(|i| row(i, false))
        .chain((0..=n).rev().map(|i| row(i, true)))
        .collect())
}
