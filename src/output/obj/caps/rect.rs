//! Four-sided fill for elongated planar ends whose radial grid would fold.
use super::*;

// Match the sharpest four turns, with equal sample counts across opposite
// sides. One spare boundary edge can terminate in a triangle on a long side.
pub(super) fn fill(
    ring: &[u32],
    v: &mut Vec<Point>,
    out: &mut Vec<[u32; 3]>,
    up: bool,
    relax: bool,
) -> Option<()> {
    let n = ring.len();
    if !(12..=128).contains(&n) {
        return None;
    }
    let p = |i: usize| v[ring[i % n] as usize];
    let turns: Vec<_> = (0..n)
        .map(|i| {
            let a = sub(p(i), p(i + n - 1));
            let b = sub(p(i + 1), p(i));
            dot(a, b) / (dot(a, a) * dot(b, b)).sqrt()
        })
        .collect();
    let mut best = (1., 0, 0);
    for h in 2..=n / 4 {
        let w = n / 2 - h;
        for i in 0..n {
            let score = [0, w + n % 2, n / 2 + n % 2, n - h]
                .map(|j| turns[(i + j) % n])
                .into_iter()
                .fold(-1., f64::max);
            if score < best.0 {
                best = (score, h, i);
            }
        }
    }
    let (_, h, i) = best;
    if h == 0 {
        return None;
    }
    let w = n / 2 - h;
    let at = |j: usize| ring[(i + j + usize::from(n % 2 == 1 && j > w / 2)) % n];
    let mut grid = Vec::<u32>::with_capacity((w + 1) * (h + 1));
    let mut cells = Vec::new();
    for y in 0..=h {
        let t = y as f64 / h as f64;
        let left = at(2 * (w + h) - y);
        let right = at(w + y);
        for x in 0..=w {
            let j = grid.len();
            let index = if y == 0 {
                at(x)
            } else if y == h {
                at(2 * w + h - x)
            } else if x == 0 {
                left
            } else if x == w {
                right
            } else {
                // Coons interpolation follows all four boundaries; subtract
                // their bilinear corner contribution once.
                let p = |i: u32| v[i as usize];
                let along = |x| mix(p(at(x)), p(at(2 * w + h - x)), t);
                let s = x as f64 / w as f64;
                let [dx, dy, _] = sub(mix(p(left), p(right), s), mix(along(0), along(w), s));
                let [x, y, z] = along(x);
                v.push([x + dx, y + dy, z]);
                (v.len() - 1) as u32
            };
            grid.push(index);
            if x > 0 && y > 0 {
                let mut q = [grid[j - w - 2], grid[j - w - 1], grid[j], grid[j - 1]];
                if n % 2 == 1 && y == 1 && x == w / 2 + 1 {
                    let spare = ring[(i + x) % n];
                    out.push([spare, q[1], q[2]]);
                    q[1] = spare;
                }
                let length = |a: u32, b: u32| {
                    let e = sub(v[a as usize], v[b as usize]);
                    dot(e, e)
                };
                // Near a smooth corner the shortest diagonal can cut
                // off a sliver. Connect that rim sample to the interior.
                let corner = relax && (x == 1 || x == w) && (y == 1 || y == h);
                let rotate = if corner {
                    (x == 1) != (y == 1)
                } else {
                    length(q[1], q[3]) < length(q[0], q[2])
                };
                if rotate {
                    q.rotate_left(1)
                }
                cells.push(q);
            }
        }
    }
    // On concave ends the interpolated grid can fold near an inside
    // corner. Relax the interior with all four boundaries pinned.
    if relax {
        for _ in 0..24 {
            for y in 1..h {
                for x in 1..w {
                    let j = y * (w + 1) + x;
                    let p = |j: usize| v[grid[j] as usize];
                    let a = mix(p(j - 1), p(j + 1), 0.5);
                    let b = mix(p(j - w - 1), p(j + w + 1), 0.5);
                    v[grid[j] as usize] = mix(a, b, 0.5);
                }
            }
        }
    }
    // Push the first ring inward at convex grid corners. Skip the
    // adjustment where the quad angle limit requires a triangle pair.
    if relax && best.0 < 0.93_f64.sqrt() && w > 3 && h > 3 {
        for j in [0, w, h * (w + 1), h * (w + 1) + w] {
            let inside = if j > w { j - w - 1 } else { j + w + 1 };
            let index = grid[if j % (w + 1) == 0 {
                inside + 1
            } else {
                inside - 1
            }] as usize;
            v[index] = mix(v[grid[j] as usize], v[index], 1.125);
        }
    }
    if !relax {
        return emit(v, out, cells, if up { 1. } else { -1. });
    }
    // The caller checks each pair and retains two triangles where a
    // corner would make an invalid quad.
    for [a, b, c, d] in cells {
        out.extend([[a, b, c], [a, c, d]]);
    }
    Some(())
}
