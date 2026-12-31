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
    let cells = grid(ring, v, out, relax, 2)?;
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

pub(super) fn grid(
    ring: &[u32],
    v: &mut Vec<Point>,
    out: &mut Vec<[u32; 3]>,
    relax: bool,
    min_side: usize,
) -> Option<Vec<[u32; 4]>> {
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
    for h in min_side..=n / 4 {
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
    Some(cells)
}

pub(super) fn sides(m: &Mesh, ring: &[u32]) -> Option<([usize; 4], [Point; 4])> {
    let n = ring.len();
    let at = |i: usize| ring[i % n];
    let p = |i: usize| m.vertices[at(i) as usize];
    let sides: Vec<_> = (0..n)
        .filter(|&i| {
            let [x, y, _] = sub(p(i + 1), p(i));
            x == 0. || y == 0.
        })
        .collect();
    let sides: [usize; 4] = sides.try_into().ok()?;
    let mut core = [[0.; 3]; 4];
    for i in 0..4 {
        let a = sides[i] + 1;
        let b = sides[(i + 1) % 4] + if i == 3 { n } else { 0 };
        if b - a < 3 {
            return None;
        }
        let mut c = p(a);
        let axis = usize::from(p(a)[0] != p(a - 1)[0]);
        if p(b)[axis] == p(b + 1)[axis] {
            return None;
        }
        c[axis] = p(b)[axis];
        core[i] = c;
    }
    Some((sides, core))
}

// A long straight side opposite short corner chords cannot support a
// uniform grid. Continue the four sides to an inner rectangle and keep
// each quarter turn local. No new sites on the wall or its straight runs.
pub(super) fn corners(m: &mut Mesh, ring: &[u32], out: &mut Vec<[u32; 3]>) -> Option<()> {
    let (sides, core) = sides(m, ring)?;
    let n = ring.len();
    let at = |i: usize| ring[i % n];
    let mut corners = Vec::new();
    let start = m.vertices.len() as u32;
    for i in 0..4 {
        let a = sides[i] + 1;
        let b = sides[(i + 1) % 4] + if i == 3 { n } else { 0 };
        if b - a > 8 {
            return None;
        }
        for j in a..b {
            corners.push([at(j), at(j + 1), start + i as u32]);
        }
    }
    m.vertices.extend(core);
    if corners.iter().any(|&t| assembly::thin(&m.vertices, t)) {
        return None;
    }
    for (i, &j) in sides.iter().enumerate() {
        let a = start + ((i + 3) % 4) as u32;
        out.extend([
            [at(j), at(j + 1), start + i as u32],
            [at(j), start + i as u32, a],
        ]);
    }
    out.extend([[start, start + 1, start + 2], [start, start + 2, start + 3]]);
    out.as_chunks::<2>()
        .0
        .iter()
        .all(|q| cell(m, q).is_some())
        .then_some(())?;
    out.extend(corners);
    Some(())
}
