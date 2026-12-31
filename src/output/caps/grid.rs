//! Build a tiled interior against a fixed ring and reject folded or acute cells.
use super::*;

#[derive(Clone, Copy)]
pub(in crate::output) enum Smooth {
    Average(usize),
    Oval,
    Balance,
    Fitted,
    Uneven,
    Border,
}

pub(in crate::output) fn patch(
    ring: &[u32],
    v: &mut Vec<Point>,
    out: &mut Vec<[u32; 3]>,
    up: bool,
    smoothing: Smooth,
) -> Option<()> {
    let start = v.len();
    let mut cells = Vec::new();
    let (uneven, rows) = tile(ring, v, out, up, smoothing, &mut cells)?;
    let sign = if up { 1. } else { -1. };
    // Averaging would pull the inset off tiny edges. Use only weighted
    // relaxation there. All other modes keep the boundary fixed too.
    if uneven && !matches!(smoothing, Smooth::Border) {
        let mut sum = vec![([0.; 3], 0); v.len() - start];
        let passes = match smoothing {
            Smooth::Average(n) => n,
            Smooth::Oval => 4,
            _ => 16,
        };
        for _ in 0..passes {
            sum.fill(([0.; 3], 0));
            for c in &cells {
                for i in 0..4 {
                    let j = c[i] as usize;
                    if j >= start {
                        let (a, n) = &mut sum[j - start];
                        *n += 1;
                        *a = mix(*a, v[c[(i + 1) % 4] as usize], 1. / *n as f64);
                    }
                }
            }
            for (p, &(a, _)) in v[start..].iter_mut().zip(&sum) {
                *p = mix(*p, a, 0.8);
            }
        }
    }
    if !matches!(smoothing, Smooth::Average(_)) {
        relax::improve(v, start, &cells, sign, smoothing)?;
    }
    if ring.len() >= 60 && matches!(smoothing, Smooth::Average(16) | Smooth::Oval) {
        if let Some((width, depth)) = rows {
            rows::simplify(v, &mut cells, width, depth, sign);
        }
    }
    emit(v, out, cells, sign)
}

// Collect the transition rows and core before moving any point.
// Return whether uneven sample spacing calls for averaging.
fn tile(
    ring: &[u32],
    v: &mut Vec<Point>,
    out: &mut Vec<[u32; 3]>,
    up: bool,
    smoothing: Smooth,
    cells: &mut Vec<[u32; 4]>,
) -> Option<(bool, Option<(usize, usize)>)> {
    let n = ring.len();
    let sign = if up { 1. } else { -1. };
    let at = |i: usize| v[ring[i % n] as usize];
    let mut mid = at(0);
    for i in 1..n {
        mid = mix(mid, at(i), 1. / (i + 1) as f64)
    }
    // Every boundary edge must see the center from its interior side.
    for i in 0..n {
        if sign * cross(sub(at(i), mid), sub(at(i + 1), mid))[2] <= 0. {
            return None;
        }
    }
    // Reduce density towards the middle. Each group consumes one
    // or three boundary edges per inner edge. An odd rim needs one triangle.
    let (lo, hi) = (0..n)
        .map(|i| {
            let e = sub(v[ring[i] as usize], v[ring[(i + 1) % n] as usize]);
            dot(e, e)
        })
        .fold((f64::INFINITY, 0_f64), |(lo, hi), d| (lo.min(d), hi.max(d)));
    let regular = hi <= lo * 1.000001;
    let k = if regular && n == 24 {
        2
    } else {
        n.div_ceil(12).max(3)
    };
    let w = 4 * k;
    // A plain oval can carry a larger core with fewer radial rows.
    let oval = matches!(smoothing, Smooth::Oval);
    let (cells_per_layer, scale) = if oval { (7, 0.70) } else { (4, 0.65) };
    let layers = (k / cells_per_layer).max(1);
    let shrink = if n == w {
        1.
    } else {
        1. - (10. / n as f64).min(0.34)
    };
    let outer: Vec<_> = (0..w)
        .map(|i| {
            let j = i * n / w;
            mix(
                mid,
                mix(at(j), at(j + 1), (i * n % w) as f64 / w as f64),
                shrink,
            )
        })
        .collect();
    let corners = [0, k, 2 * k, 3 * k].map(|i| mix(mid, outer[i], scale));
    fn add(v: &mut Vec<Point>, p: Point) -> u32 {
        v.push(p);
        v.len() as u32 - 1
    }
    // Separate a tightly spaced boundary from the 3:1 transition. The
    // gap scales the usual inset by the geometric mean of the minimum
    // and maximum edge lengths, normalized to the longest edge.
    let border;
    let ring = if matches!(smoothing, Smooth::Border) {
        let gap = (1. - shrink) * (lo / hi).sqrt().sqrt();
        border = ring
            .iter()
            .map(|&i| add(v, mix(v[i as usize], mid, gap)))
            .collect::<Vec<_>>();
        for i in 0..n {
            let j = (i + 1) % n;
            cells.push([ring[i], ring[j], border[j], border[i]]);
        }
        &border[..]
    } else {
        ring
    };
    let mut inner = ring.to_vec();
    if n != w {
        inner = outer.iter().copied().map(|p| add(v, p)).collect();
        let mut j = 0;
        for i in 0..w {
            let next = (i + 1) % w;
            let target = (i + 1) * n;
            let step = if next == 0 {
                n - j
            } else if n % 2 == 1 && i == w / 2 {
                2
            } else if target > (j + 2) * w {
                3
            } else {
                1
            };
            if j + step > n {
                return None;
            }
            let (a, b, c, d) = (ring[j], ring[(j + step) % n], inner[next], inner[i]);
            match step {
                1 => cells.push([a, b, c, d]),
                2 => {
                    cells.push([a, ring[j + 1], c, d]);
                    out.push([ring[j + 1], b, c]);
                }
                3 => {
                    let p = ring[j + 1];
                    let q = ring[j + 2];
                    let [x, y] = [(p, 0.30), (q, 0.70)].map(|(id, t)| {
                        let p = mix(v[id as usize], mix(outer[i], outer[next], t), 0.46);
                        add(v, p)
                    });
                    cells.extend([[a, p, x, d], [p, q, y, x], [q, b, c, y], [d, x, y, c]]);
                }
                _ => return None,
            }
            j += step;
        }
    }
    // Keep an oval core up to 20 cells across (12 samples per cell).
    // At 240 samples reduce the ring again to bound the quadratic grid.
    // Circular patches retain their original split and vertex order.
    let mut rows = None;
    if oval && n >= 240 {
        // Relax through the shared ring as a single patch, with only the
        // original perimeter locked. The ring shrinks by about 3:1.
        tile(&inner, v, out, up, smoothing, cells)?;
    } else if !oval && regular && n >= 84 {
        patch(&inner, v, out, up, smoothing)?;
    } else {
        rows = Some((w, layers));
        let side = k + 1;
        let mut grid = vec![0; side * side];
        for y in 0..=k {
            let t = y as f64 / k as f64;
            for x in 0..=k {
                grid[y * side + x] = add(
                    v,
                    mix(
                        mix(corners[0], corners[3], t),
                        mix(corners[1], corners[2], t),
                        x as f64 / k as f64,
                    ),
                );
                if x > 0 && y > 0 {
                    let i = y * side + x;
                    cells.push([grid[i - side - 1], grid[i - side], grid[i], grid[i - 1]]);
                }
            }
        }
        for layer in (0..layers).rev() {
            let mut row = Vec::with_capacity(w);
            for i in 0..w {
                let j = i % k;
                let id = grid[[j, j * side + k, k * side + k - j, (k - j) * side][i / k]];
                row.push(if layer == 0 {
                    id
                } else {
                    let p = v[id as usize];
                    add(v, mix(p, outer[i], layer as f64 / layers as f64))
                });
            }
            for i in 0..w {
                let j = (i + 1) % w;
                cells.push([inner[i], inner[j], row[j], row[i]]);
            }
            inner = row;
        }
    }
    Some((hi > 1.01 * lo, rows))
}

pub(super) fn emit(
    v: &[Point],
    out: &mut Vec<[u32; 3]>,
    cells: Vec<[u32; 4]>,
    sign: f64,
) -> Option<()> {
    for cell @ [a, b, c, d] in cells {
        let p = cell.map(|i| v[i as usize]);
        for i in 0..4 {
            let x = sub(p[(i + 1) % 4], p[i]);
            let y = sub(p[(i + 3) % 4], p[i]);
            let det = sign * cross(x, y)[2];
            if det <= 0. || det * det < 0.031 * dot(x, x) * dot(y, y) {
                return None;
            }
        }
        out.extend([[a, b, c], [a, c, d]]);
    }
    Some(())
}
