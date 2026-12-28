//! Improve planar ends and plates for polygon export. Work in local
//! coordinates, before placement, reflection and UV charting.
use super::*;
mod rect;
use crate::eval::Solid;

pub(in crate::output) fn fill(scene: &Scene, b: &mut Batch, quality: Resolution) {
    let independent = scene.seats.is_empty() && scene.fits().is_empty();
    let mut users = vec![0; b.shapes.len()];
    let mut spare = crate::mesh::MAX_TRIANGLES;
    for &id in &b.indices {
        users[id] += 1;
        spare = spare.saturating_sub(b.shapes[id].faces.len());
    }
    let shared = if independent {
        joints::align(scene, b, quality, &users, &mut spare)
    } else {
        BTreeMap::new()
    };
    for (p, &id) in scene.parts().iter().zip(&b.indices) {
        let n = std::mem::take(&mut users[id]);
        if n == 0 {
            continue;
        }
        let plate = match &*p.solid {
            Solid::Extrude(e) => Some((&e.boundary, false)),
            Solid::Revolve(r) if b.refined[id] == Refinement::Base => {
                r.boundary.as_deref().map(|p| (p, true))
            }
            _ => None,
        };
        if let Some((boundary, turned)) = plate.filter(|_| independent) {
            let m = &mut b.shapes[id];
            if let Some(new) = plates::improve(
                m,
                boundary,
                spare / n,
                b.refined[id] == Refinement::Plate,
                turned,
            ) {
                spare = spare + m.faces.len() * n - new.faces.len() * n;
                *m = new;
                b.refined[id] = Refinement::Plate;
            }
            continue;
        }
        match &*p.solid {
            Solid::Cylinder { .. } => {}
            Solid::Route(r) if r.rolled && independent => {}
            Solid::Route(r) if r.is_spline() => {
                if independent {
                    let m = &mut b.shapes[id];
                    if let Some(new) = rails::improve(
                        m,
                        r,
                        quality,
                        spare / n,
                        shared.get(&id).map_or(&[], Vec::as_slice),
                    ) {
                        spare = spare + m.faces.len() * n - new.faces.len() * n;
                        *m = new;
                    }
                }
            }
            Solid::Route(r) if matches!(r.source(), crate::sweep::route::Source::Guided(_)) => {
                if r.outline().is_empty() && r.core == 0. {
                    let m = &mut b.shapes[id];
                    let before = m.faces.len();
                    if guided(m, r, spare / n).is_some() {
                        spare = spare + before * n - m.faces.len() * n;
                    }
                }
                continue;
            }
            Solid::Revolve(body) if body.untrimmed() => {}
            _ => continue,
        }
        let m = &mut b.shapes[id];
        let before = m.faces.len();
        if matches!(&*p.solid, Solid::Route(r) if r.rolled) {
            // A rolled contour may already form good quads even when its
            // individual triangles are thin. Keep the better whole mesh.
            if before > 4096 {
                continue;
            }
            let mut test = m.clone();
            if ends(&mut test, spare / n, true)
                && plates::better(m, &test, false, false)
                && test.validate().is_ok()
            {
                *m = test;
            }
        } else {
            ends(m, spare / n, false);
        }
        spare = spare + before * n - m.faces.len() * n;
    }
}

fn ends(m: &mut Mesh, mut room: usize, rolled: bool) -> bool {
    let (low, high) = m
        .vertices
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p[2]), hi.max(p[2]))
        });
    let mut changed = false;
    for (z, up) in [(low, false), (high, true)] {
        let before = m.faces.len();
        if replace(m, z, up, room, rolled) {
            room = room + before - m.faces.len();
            changed = true
        }
    }
    if changed {
        crate::sweep::compact(m);
    }
    changed
}

// A guided oval ends in two planar fans perpendicular to its path.
// Use each section's own axes. Keep the sampled rim and all rails, and
// commit both ends together only if the sampler emitted two complete fans.
fn guided(m: &mut Mesh, route: &crate::sweep::route::Route, room: usize) -> Option<()> {
    let last = m.vertices.len().checked_sub(2)?;
    let count = m
        .faces
        .iter()
        .rev()
        .take_while(|t| t[0] as usize == last + 1)
        .count();
    if !(16..=512).contains(&count) {
        return None;
    }
    let start = m.faces.len().checked_sub(count * 2)?;
    let mut points = Vec::new();
    let mut faces = Vec::new();
    let ids: Vec<_> = (0..count as u32).collect();
    for (end, t) in [0., route.spans() as f64].into_iter().enumerate() {
        let [center, u, v] = route.frame(t);
        let unit = |a: Point| a.map(|x| x / dot(a, a).sqrt());
        let [u, v] = [u, v].map(unit);
        let up = end == 1;
        let fan = &m.faces[start + end * count..][..count];
        let mut xy = Vec::with_capacity(count);
        let mut indices = Vec::with_capacity(count);
        for (i, &[k, a, b]) in fan.iter().enumerate() {
            let (p, q) = if up { (a, b) } else { (b, a) };
            if k as usize != last + end
                || p as usize >= last
                || q != fan[(i + 1) % count][if up { 1 } else { 2 }]
            {
                return None;
            }
            let delta = sub(m.vertices[p as usize], center);
            xy.push([dot(delta, u), dot(delta, v), 0.]);
            indices.push(p);
        }
        if !up {
            xy.reverse();
            indices.reverse();
        }
        let mut grid = Vec::new();
        patch(&ids, &mut xy, &mut grid, up, 16)?;
        for &[x, y, _] in &xy[count..] {
            indices.push((last + points.len()) as u32);
            points.push(crate::sweep::route::Route::point([center, u, v], [x, y]));
        }
        faces.extend(grid.into_iter().map(|tri| tri.map(|i| indices[i as usize])));
    }
    if faces.len() > 2 * count + room {
        return None;
    }
    m.vertices.truncate(last);
    m.vertices.extend(points);
    m.faces.truncate(start);
    m.faces.extend(faces);
    Some(())
}

// Follow the boundary in the direction opposite the side wall.
// A second loop (for example, an annular land) disqualifies the cap.
fn replace(m: &mut Mesh, z: f64, up: bool, room: usize, rolled: bool) -> bool {
    let flat = |f: &[u32; 3]| f.iter().all(|&i| m.vertices[i as usize][2] == z);
    let mut edges = Vec::new();
    let mut count = 0;
    for f in &m.faces {
        if flat(f) {
            count += 1;
            continue;
        }
        for i in 0..3 {
            let (a, b) = (f[i], f[(i + 1) % 3]);
            if m.vertices[a as usize][2] == z && m.vertices[b as usize][2] == z {
                edges.push((b, a))
            }
        }
    }
    let n = edges.len();
    if !(12..=512).contains(&n) || count == 0 {
        return false;
    }
    edges.sort_unstable();
    let mut ring = Vec::with_capacity(n);
    let first = edges[0].0;
    let mut v = first;
    for _ in 0..n {
        ring.push(v);
        let Ok(i) = edges.binary_search_by_key(&v, |e| e.0) else {
            return false;
        };
        v = edges[i].1;
        if v == first {
            break;
        }
    }
    if v != first || ring.len() != n || edges.windows(2).any(|e| e[0].0 == e[1].0) {
        return false;
    }
    let start = m.vertices.len();
    let mut grid = Vec::new();
    // A single oriented loop, positive triangles and unchanged area are
    // required even for odd rims with one unpaired transition triangle.
    let area = |v: &[Point], f: &[u32; 3]| {
        let [a, b, c] = f.map(|i| v[i as usize]);
        let dz = cross(sub(b, a), sub(c, a))[2];
        if up {
            dz
        } else {
            -dz
        }
    };
    let before: f64 = m
        .faces
        .iter()
        .filter(|f| flat(f))
        .map(|f| area(&m.vertices, f))
        .sum();
    // A fan has n triangles. A triangulated contour without a centre
    // has n-2. Try a denser rectangular patch only on a poor contour.
    let contour = count + 2 == n
        && m.faces
            .iter()
            .filter(|t| flat(t) && assembly::thin(&m.vertices, **t))
            .count()
            >= n / 4;
    if rolled && !contour {
        return false;
    }
    let refined = count > n
        && (65..=128).contains(&n)
        && m.faces
            .iter()
            .any(|t| flat(t) && assembly::thin(&m.vertices, *t));
    let radial = patch(&ring, &mut m.vertices, &mut grid, up, 16).is_some();
    let clean = |m: &Mesh, grid: &[[u32; 3]], allow_split: bool| {
        // The odd-rim transition precedes all pairs. Test the same
        // corners the writer sees, including both possible diagonals.
        let odd = grid.len() % 2;
        if grid.len() > room + count {
            return false;
        }
        (odd == 0 || !assembly::thin(&m.vertices, grid[0]))
            && grid[odd..].as_chunks::<2>().0.iter().all(|pair| {
                cell(m, pair).is_some()
                    || allow_split && pair.iter().all(|&t| !assembly::thin(&m.vertices, t))
            })
    };
    if !radial || !clean(m, &grid, false) {
        let retry = radial.then(|| (m.vertices[start..].to_vec(), std::mem::take(&mut grid)));
        m.vertices.truncate(start);
        grid.clear();
        let mut smoother = radial
            && patch(&ring, &mut m.vertices, &mut grid, up, 64).is_some()
            && clean(m, &grid, false);
        // On a densely sampled odd rim, the single transition can
        // land in a cluster of short edges. Turn the four-sided core
        // by half a side before giving up, keeping the same cell count.
        if radial && !smoother && n > 128 && n % 2 == 1 {
            m.vertices.truncate(start);
            grid.clear();
            ring.rotate_left(n / 8);
            smoother = patch(&ring, &mut m.vertices, &mut grid, up, 96).is_some()
                && clean(m, &grid, false);
        }
        if !smoother {
            m.vertices.truncate(start);
            grid.clear();
            if !(count == n || contour || refined)
                || rect::fill(&ring, &mut m.vertices, &mut grid, up, contour || refined).is_none()
                || (contour || radial || refined) && !clean(m, &grid, true)
            {
                m.vertices.truncate(start);
                let Some((points, faces)) = retry else {
                    return false;
                };
                m.vertices.extend(points);
                grid = faces;
            }
        }
    }
    if grid.len() > room + count
        || grid
            .iter()
            .map(|f| area(&m.vertices, f))
            .try_fold(0., |sum, a| (a > 0.).then_some(sum + a))
            .is_none_or(|sum| (sum - before).abs() > before * 1e-9)
    {
        m.vertices.truncate(start);
        return false;
    }
    m.faces
        .retain(|f| !f.iter().all(|&i| m.vertices[i as usize][2] == z));
    m.faces.extend(grid);
    true
}

pub(super) fn mix(a: Point, b: Point, t: f64) -> Point {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn patch(
    ring: &[u32],
    v: &mut Vec<Point>,
    out: &mut Vec<[u32; 3]>,
    up: bool,
    passes: usize,
) -> Option<()> {
    let start = v.len();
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
    let layers = (k / 4).max(1);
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
    let corners = [0, k, 2 * k, 3 * k].map(|i| mix(mid, outer[i], 0.65));
    fn add(v: &mut Vec<Point>, p: Point) -> u32 {
        v.push(p);
        v.len() as u32 - 1
    }
    let mut cells = Vec::new();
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
    // Repeat the 3:1 transition instead of filling a uniformly sampled
    // disk with a quadratic grid. At most two extra levels for 512 points.
    if regular && n >= 84 {
        patch(&inner, v, out, up, passes)?;
    } else {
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
    // Smooth the interior only where rail spacing is uneven. The boundary
    // and its correspondence to the adjacent piece must stay exact.
    if hi > 1.01 * lo {
        let mut sum = vec![([0.; 3], 0); v.len() - start];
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
    emit(v, out, cells, sign)
}

fn emit(v: &[Point], out: &mut Vec<[u32; 3]>, cells: Vec<[u32; 4]>, sign: f64) -> Option<()> {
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
