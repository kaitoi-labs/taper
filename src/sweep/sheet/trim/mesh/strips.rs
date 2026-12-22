//! Join facing, subdivided edges across flat gaps between opening frames.
//! The rim samples and all contacts with neighboring cells stay in place.
use super::*;
use std::collections::BTreeSet;

type Edge = (u32, u32);

// On an orthogonal, uniformly spaced control net the parameter grid is
// linear on both skins, so removing an interior point preserves the plane.
pub(super) fn flat_scale(sheet: &Sheet) -> Option<Uv> {
    let g = sheet.grid;
    if g.closed || sheet.opening_count() < 2 {
        return None;
    }
    let p = &sheet.points;
    let [x, y] = [1, g.cols].map(|i| sub(p[i], p[0]));
    let scale = [x, y].map(|v| dot(v, v).sqrt());
    let eps = 1e-9 * scale[0].min(scale[1]);
    if eps <= 0. || dot(x, y).abs() > eps * scale[0] {
        return None;
    }
    for (i, &q) in p.iter().enumerate() {
        if i % g.cols != 0 && gap(sub(q, p[i - 1]), x) > eps
            || i % g.size() >= g.cols && gap(sub(q, p[i - g.cols]), y) > eps
        {
            return None;
        }
    }
    Some(scale)
}

pub(super) fn connect(
    scale: Option<Uv>,
    limits: Uv,
    cuts: &BTreeMap<Edge, Vec<u32>>,
    uv: &mut Vec<Uv>,
    row: u32,
    faces: &mut Vec<[u32; 3]>,
    mut adjust: Option<&mut Vec<(u32, Uv)>>,
) -> BTreeSet<Edge> {
    let mut used = BTreeSet::new();
    let Some(scale) = scale else {
        return used;
    };
    let dense = adjust.is_some();
    let mut border = vec![];

    for (&(a, b), one) in cuts {
        let n = one.len() + 1;
        if n < 4 || used.contains(&(a, b)) {
            continue;
        }
        // The directed edge has the gap on its left. Walk across one
        // cell, or two when another opening added an intervening grid line.
        let axis = usize::from(a.abs_diff(b) > 1);
        let stride = if axis == 0 { row } else { 1 };
        let next = |i| {
            if (a < b) == (axis == 0) {
                i + stride
            } else {
                i - stride
            }
        };
        let clear = |a, b, c, d| !cuts.contains_key(&(b, c)) && !cuts.contains_key(&(d, a));
        let (mut c, mut d) = (next(b), next(a));
        if !clear(a, b, c, d) {
            continue;
        }
        let at = |i: u32| uv[i as usize][axis];
        let delta = at(b) - at(a);
        let pitch = delta.abs() * scale[axis] / n as f64;
        // Measure depth in units of one step along the denser edge.
        let depth = |i: u32, j: u32| {
            (uv[i as usize][1 - axis] - uv[j as usize][1 - axis]).abs() * scale[1 - axis] / pitch
        };
        if !one
            .iter()
            .enumerate()
            .all(|(j, &i)| ((at(i) - at(a)) / delta * n as f64 - (j + 1) as f64).abs() < 1e-8)
        {
            continue;
        }
        let across = uv[c as usize][1 - axis];
        if across == 0. || across == limits[1 - axis] {
            // Three or four intervals per half keep each new fan small.
            if matches!(n, 6 | 8) && (2.25..=9.).contains(&depth(a, d)) {
                let aspect = depth(a, d) / n as f64;
                border.push(([a, b, c, d], one, aspect));
            }
            continue;
        }
        let mut seam = None;
        if !cuts.contains_key(&(c, d)) {
            let (u, v) = (next(c), next(d));
            if !clear(d, c, u, v) || depth(a, d).min(depth(d, v)) < 0.25 {
                continue;
            }
            seam = Some([d, c]);
            (c, d) = (u, v);
        }
        let Some(two) = cuts.get(&(c, d)) else {
            continue;
        };
        // Keep opposite sides at most five pitches apart so the triangles
        // in a regular row have no angles smaller than atan(1/5).
        if two.len() > one.len() || !(0.25..=(n as f64 * 0.5).min(5.)).contains(&depth(a, d)) {
            continue;
        }
        let start = faces.len();
        let aligned = |i, j| (at(i) - at(j)).abs() * scale[axis] <= 1e-8 * pitch;
        // Orient the diagonals consistently across both directions of the grid.
        if bridge(
            faces,
            [a, b, c, d],
            one,
            two,
            seam,
            aligned,
            dense && axis == 1,
        ) {
            used.extend([(a, b), (c, d)]);
        } else {
            faces.truncate(start);
        }
    }
    // Each flat gap saved at least one center. Spend at most that many
    // splitting large outer fans, leaving every boundary edge untouched.
    if border.len() <= used.len() / 2 {
        for ([a, b, c, d], run, aspect) in border {
            let tall = dense && aspect > 1.;
            let inset = if tall {
                0.3 * aspect
            } else {
                0.25 * aspect.max(1.)
            };
            // Move the two centers slightly toward the rim on the long span.
            let at_depth = |a: u32, d: u32| {
                let (p, q) = (uv[a as usize], uv[d as usize]);
                if tall {
                    from_fn(|k| p[k] + 0.425 * (q[k] - p[k]))
                } else {
                    mid(p, q)
                }
            };
            let left = at_depth(a, d);
            let right = at_depth(b, c);
            let at = |t: f64| from_fn(|k| left[k] + t * (right[k] - left[k]));
            let l = uv.len() as u32;
            let r = l + 1;
            uv.extend([at(inset), at(1. - inset)]);
            // An eight-step margin leaves two four-step fans against
            // a single outer edge. Widen their outer corners together
            // with the intervening shoulder. Never move a rim or endpoint.
            if let Some(trial) = adjust.as_mut().filter(|_| run.len() == 7 && aspect >= 0.8) {
                let [p, q, s] = [a, b, d].map(|i| uv[i as usize]);
                let place =
                    |x: f64, y: f64| from_fn(|i| p[i] + x * (q[i] - p[i]) + y * (s[i] - p[i]));
                let (x, y) = if tall {
                    (0.41, 1. - 0.6 / aspect)
                } else {
                    (0.35 * aspect, 0.5)
                };
                trial.push((l, place(x, y)));
                trial.push((r, place(1. - x, y)));
                for (j, &index) in run.iter().enumerate() {
                    let t = (j as f64 - 3.) / 4.;
                    // Ease the central stations toward the fans on a deep margin.
                    let (x, y) = if tall {
                        (
                            t * (0.32 + 0.1 * t * t),
                            (0.05 * (1. - t * t).powi(5) - 0.01 - 0.08 * t * t) / aspect,
                        )
                    } else {
                        (0.39 * t, -0.09 * t * t)
                    };
                    trial.push((index, place(0.5 + x, y)));
                }
            }
            triangle(faces, l, d, a);
            let half = run.len().div_ceil(2);
            let mut prev = a;
            for (j, &u) in run.iter().chain([&b]).enumerate() {
                if j == half {
                    triangle(faces, l, prev, r);
                }
                triangle(faces, if j < half { l } else { r }, prev, u);
                prev = u;
            }
            triangle(faces, r, b, c);
            skins(faces, [l, r, c, d]);
            used.insert((a, b));
        }
    }
    used
}

// Match consecutive stations, allowing a single skipped point per
// interval. At a crossed grid line the two ends need a transition too.
// The caller rolls back the row unless both edges are consumed.
fn bridge(
    faces: &mut Vec<[u32; 3]>,
    [a, b, c, d]: [u32; 4],
    one: &[u32],
    two: &[u32],
    seam: Option<[u32; 2]>,
    aligned: impl Fn(u32, u32) -> bool,
    reverse: bool,
) -> bool {
    let mut other = two.iter().rev().chain([&c]).peekable();
    let (mut l, mut r) = (a, d);
    let mut skipped = None;
    for &u in one.iter().chain([&b]) {
        let Some(&&v) = other.peek() else {
            break;
        };
        if !aligned(u, v) {
            if skipped.is_some() || (l == a && seam.is_some()) {
                break;
            }
            skipped = Some(u);
            continue;
        }
        other.next();
        if let Some(m) = skipped.take() {
            if u == b && seam.is_some() {
                break;
            }
            step(faces, [u, m, l], [v, r], false);
        } else if let Some([i, _]) = seam.filter(|_| l == a) {
            step(faces, [l, i, r], [u, v], false);
        } else if let Some([_, j]) = seam.filter(|_| u == b) {
            step(faces, [v, j, u], [r, l], false);
        } else {
            skins(faces, if reverse { [u, v, r, l] } else { [l, u, v, r] });
        }
        (l, r) = (u, v);
    }
    (l, r) == (b, c)
}
