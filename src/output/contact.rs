//! On automatic assemblies the explicitly fitted member may inherit the
//! host's facets. Operate after local mesh caching and before serialization.
use super::*;
use crate::eval::{Seat, Solid};
use crate::mesh::MAX_TRIANGLES;

pub(super) fn coordinate(
    scene: &Scene,
    batch: &mut Batch,
    quality: Resolution,
    keep_print: bool,
) -> bool {
    let mut budget = 4 * MAX_TRIANGLES;
    let mut changed = false;
    let mut room = MAX_TRIANGLES.saturating_sub(
        batch
            .indices
            .iter()
            .map(|&id| batch.shapes[id].faces.len())
            .sum(),
    );
    for seat in &scene.seats {
        let find = |name: &str| scene.parts().iter().position(|p| p.path == name);
        // A later cast may have consumed a member.
        let (Some(host), Some(base)) = (find(&seat.host), find(&seat.base)) else {
            continue;
        };
        let index = batch.indices[base];
        if batch.indices.iter().filter(|&&i| i == index).count() != 1 {
            continue;
        }
        let wall = batch.indices[host];
        let support = &batch.shapes[wall];
        let host = &scene.parts()[host];
        let base = &scene.parts()[base];
        let Some(work) = budget.checked_sub(support.faces.len()) else {
            break;
        };
        budget = work;
        let (mesh, refined) = match fit(scene, seat, host, base, support, &mut budget) {
            Some(Fit::Ready(mesh)) => (mesh, None),
            Some(Fit::VolumeMiss) => {
                // Retry once on a single-use loft. Cylinders can share
                // circular grids and sheets can carry matched panels.
                let (Solid::Route(_), Some(sag)) = (&*host.solid, quality.adaptive) else {
                    continue;
                };
                if batch.indices.iter().filter(|&&i| i == wall).count() != 1
                    || scene.seats.iter().filter(|s| s.host == seat.host).count() != 1
                {
                    continue;
                }
                let finer = Resolution {
                    adaptive: Some(sag * 0.5),
                    ..quality
                };
                let Ok(next) = sampled(&host.solid, finer, Sampling::Assembly) else {
                    continue;
                };
                let Some(work) = budget.checked_sub(next.faces.len()) else {
                    continue;
                };
                budget = work;
                let Some(Fit::Ready(mesh)) = fit(scene, seat, host, base, &next, &mut budget)
                else {
                    continue;
                };
                (mesh, Some(next))
            }
            None => continue,
        };
        // Commit the pair together. A failed trial must leave both
        // original samples available to every output format.
        let available = room + batch.shapes[index].faces.len() + support.faces.len();
        let needed = mesh.faces.len() + refined.as_ref().unwrap_or(support).faces.len();
        if needed > available {
            continue;
        }
        room = available - needed;
        let mut replace = |id: usize, m| {
            let original = std::mem::replace(&mut batch.shapes[id], m);
            if keep_print {
                batch.print.insert(id, original);
            }
        };
        replace(index, mesh);
        if let Some(next) = refined {
            replace(wall, next);
        }
        changed = true;
    }
    changed
}

enum Fit {
    Ready(Mesh),
    VolumeMiss,
}

fn fit(
    scene: &Scene,
    seat: &Seat,
    host: &Instance,
    base: &Instance,
    support: &Mesh,
    budget: &mut usize,
) -> Option<Fit> {
    let [w, d, h] = seat.size;
    let [x, y] = [w * 0.5, d * 0.5];
    let p = [[-x, -y], [x, -y], [x, y], [-x, y]];
    let edges = (0..4).map(|i| (p[i], p[(i + 1) % 4])).collect();
    // Work in the mutual parent's coordinates, before any placement,
    // reflection, or translation to a distant world origin.
    let frame = scene.groups()[seat.group].local;
    let relative = sub(frame.origin, host.at);
    let local = |p: Point| frame.axes.map(|axis| dot(sub(p, relative), axis));
    let round = match host.solid.as_ref() {
        Solid::Cylinder { radius, .. } => Some(*radius),
        _ => None,
    };
    let project = |mut p: Point| {
        if let Some(r) = round {
            p[0] *= 1. + seat.gap / r;
            p[1] *= 1. + seat.gap / r;
        }
        local(p)
    };
    let gap = if round.is_some() { 0. } else { seat.gap };
    let front = matches!(host.solid.as_ref(), Solid::Sheet(_));
    let faces = support
        .faces
        .iter()
        .filter(|t| !front || t.iter().all(|&i| (i as usize) < support.vertices.len() / 2))
        .map(|t| t.map(|i| project(support.vertices[i as usize])));
    let mut m = crate::turn::prism::imprint(&[edges], faces, |p| [h, p[2] + gap], budget)?;
    if m.faces.is_empty()
        || m.vertices
            .as_chunks::<2>()
            .0
            .iter()
            .any(|p| p[1][2] + 0.001 > h)
    {
        return None;
    }
    // Demand a single full rectangular footprint. No missing regions,
    // folded projections or interior walls.
    let mut area = 0.;
    let mut straight = true;
    let mut skins = 0;
    for &t in &m.faces {
        let [a, b, c] = t.map(|i| m.vertices[i as usize]);
        if t.iter().all(|i| i % 2 == 0) {
            skins += 2;
            area += cross(sub(b, a), sub(c, a))[2] * 0.5;
        } else if t.iter().all(|i| i % 2 != 0) {
            let n = cross(sub(b, a), sub(c, a));
            straight &= n[1].abs() <= 1e-12 * n[2].abs();
        } else if !(0..2).any(|k| {
            (a[k].abs() - [x, y][k]).abs() < 1e-7
                && (b[k] - a[k]).abs() < 1e-7
                && (c[k] - a[k]).abs() < 1e-7
        }) {
            return None;
        }
    }
    if (area / (w * d) - 1.).abs() > 1e-9 {
        return None;
    }
    if (m.volume() / base.solid.volume() - 1.).abs() > 0.005 {
        return Some(Fit::VolumeMiss);
    }
    if straight {
        m = strips(&m, y, h)?;
    } else {
        // Two passes let three cuts close to the same corner coalesce.
        for _ in 0..2 {
            let count = trim(&mut m, [x, y], skins);
            if count == skins {
                break;
            }
            skins = count;
        }
        relax_top(&mut m, skins);
        // A collapse must not flip a triangle or leave a flat ear.
        for &tri in &m.faces[..skins] {
            let [a, b, c] = tri.map(|i| m.vertices[i as usize]);
            if (cross(sub(b, a), sub(c, a))[2] > 0.) != (tri[0] % 2 == 0) {
                return None;
            }
        }
        sides(&mut m, skins)?;
    }
    if round.is_some() {
        // The prism in a cylindrical mount grows along the local -Y axis.
        let f = scene.groups()[base.parent?].local;
        for v in &mut m.vertices {
            *v = f.axes.map(|a| dot(a, sub(*v, f.origin)));
        }
    }
    if m.faces.len() > MAX_TRIANGLES {
        return None;
    }
    m.validate().ok()?;
    for &tri in &m.faces {
        let points = tri.map(|i| metres(m.vertices[i as usize]));
        check_triangle(points, points.map(rounded)).ok()?;
    }
    Some(Fit::Ready(m))
}

// The two triangles of a straight wall lie in the same plane. Remove
// cuts left by their diagonal and carry the profile across the depth.
fn strips(m: &Mesh, half_depth: f64, top: f64) -> Option<Mesh> {
    let mut points: Vec<_> = m
        .vertices
        .iter()
        .skip(1)
        .step_by(2)
        .map(|v| [v[0], v[2]])
        .collect();
    points.sort_unstable_by(|a, b| a[0].total_cmp(&b[0]));
    points.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-9);
    let mut mesh = Mesh::default();
    let mut quad = |[a, b, c, d]: [u32; 4]| mesh.faces.extend([[a, b, c], [a, c, d]]);
    for (i, &[x, z]) in points.iter().enumerate() {
        if i > 0 && i + 1 < points.len() {
            let [[u, a], [v, b]] = [points[i - 1], points[i + 1]];
            if (z - a - (x - u) * (b - a) / (v - u)).abs() < 1e-9 {
                continue;
            }
        }
        let j = mesh.vertices.len() as u32;
        mesh.vertices.extend([
            [x, -half_depth, z],
            [x, half_depth, z],
            [x, half_depth, top],
            [x, -half_depth, top],
        ]);
        if j as usize > MAX_TRIANGLES / 2 {
            return None;
        }
        if j == 0 {
            quad([3, 2, 1, 0]);
        } else {
            for a in 0..4 {
                let b = (a + 1) % 4;
                quad([j - 4 + a, j - 4 + b, j + b, j + a]);
            }
        }
    }
    let n = mesh.vertices.len() as u32;
    if n < 8 {
        return None;
    }
    quad([n - 4, n - 3, n - 2, n - 1]);
    Some(mesh)
}

// A cut just past a corner can leave a very short segment along the
// footprint. Subdivide only the tall edges beside it. Both neighbors
// use the same vertical chain, so the join has no hanging vertices.
fn sides(m: &mut Mesh, start: usize) -> Option<()> {
    let walls = m.faces.split_off(start);
    let rim = || walls.iter().step_by(2).map(|&[a, b, _]| (a, b));
    let mut steps = BTreeMap::new();
    for (a, b) in rim() {
        let edge = sub(m.vertices[a as usize], m.vertices[b as usize]);
        let width = dot(edge, edge).sqrt();
        for v in [a, b] {
            let length = m.vertices[v as usize][2] - m.vertices[v as usize + 1][2];
            let n = (length / (54. * width)).ceil().clamp(1., 16.) as u32;
            let count = steps.entry(v).or_insert(1);
            *count = n.max(*count);
        }
    }
    // Reserve the side count before allocating the extra vertices.
    if start + steps.values().map(|&n| 2 * n as usize).sum::<usize>() > MAX_TRIANGLES {
        return None;
    }
    let mut lines = BTreeMap::new();
    for (v, n) in steps {
        let mut line = vec![v];
        let mut p = m.vertices[v as usize];
        let drop = (p[2] - m.vertices[v as usize + 1][2]) / n as f64;
        for _ in 1..n {
            line.push(m.vertices.len() as u32);
            p[2] -= drop;
            m.vertices.push(p);
        }
        line.push(v + 1);
        lines.insert(v, line);
    }
    for (a, b) in rim() {
        let (u, v) = (&lines[&a], &lines[&b]);
        let (mut i, mut j) = (0, 0);
        while i + 1 < u.len() || j + 1 < v.len() {
            if (2 * j + 1) * (u.len() - 1) <= (2 * i + 1) * (v.len() - 1) {
                m.faces.push([u[i], v[j], v[j + 1]]);
                j += 1;
            } else {
                m.faces.push([u[i], v[j], u[i + 1]]);
                i += 1;
            }
        }
    }
    Some(())
}
// The trim can pass almost exactly through a host vertex. If a short
// edge ends on the boundary, move one end there only if all incident
// host planes predict the new height within 0.24 µm per pass.
fn trim(m: &mut Mesh, half: [f64; 2], skins: usize) -> usize {
    let mut dest: Vec<_> = (0..m.vertices.len() as u32).collect();
    let mut fixed = vec![false; dest.len()];
    for &[a, b, _] in m.faces[skins..].iter().step_by(2) {
        let (mut a, mut b) = (a as usize + 1, b as usize + 1);
        let [u, v] = [a, b].map(|i| m.vertices[i]);
        if (u[0] - v[0]).hypot(u[1] - v[1]) > 0.025 || dest[a] != a as u32 || dest[b] != b as u32 {
            continue;
        }
        let corner = |p: Point| (0..2).all(|k| (p[k].abs() - half[k]).abs() < 1e-8);
        if fixed[a] || corner(u) {
            std::mem::swap(&mut a, &mut b);
        }
        if !fixed[a] && !corner(m.vertices[a]) {
            dest[a] = b as u32;
            fixed[b] = true;
        }
    }
    for &t in &m.faces[..skins] {
        if t[0] % 2 == 0 || t.iter().all(|&i| dest[i as usize] == i) {
            continue;
        }
        let [a, b, c] = t.map(|i| m.vertices[i as usize]);
        let n = cross(sub(b, a), sub(c, a));
        for i in t {
            let j = dest[i as usize];
            if i != j && dot(n, sub(m.vertices[j as usize], a)).abs() > 0.00024 * n[2].abs() {
                dest[i as usize] = i;
            }
        }
    }
    let mut next = 0;
    for i in (1..dest.len()).step_by(2) {
        if dest[i] as usize == i {
            m.vertices[next] = m.vertices[i - 1];
            m.vertices[next + 1] = m.vertices[i];
            dest[i - 1] = next as u32;
            next += 2;
        }
    }
    m.vertices.truncate(next);
    for i in (1..dest.len()).step_by(2) {
        dest[i - 1] = dest[dest[i] as usize - 1];
        dest[i] = dest[i - 1] + 1;
    }
    let mut sides = 0;
    m.faces.retain_mut(|t| {
        *t = t.map(|i| dest[i as usize]);
        let [a, b, c] = *t;
        if a == b || b == c || c == a {
            return false;
        }
        sides += usize::from(a % 2 == b % 2 && b % 2 == c % 2);
        true
    });
    sides
}

// Only the interior of the flat top is free to move. Relax one step
// toward the neighboring vertices to avoid repeating slivers from the cut.
fn relax_top(m: &mut Mesh, skins: usize) {
    let mut sums = vec![[0.; 3]; m.vertices.len() / 2];
    for &[a, _, _] in m.faces[skins..].iter().step_by(2) {
        sums[a as usize / 2][2] = f64::NEG_INFINITY;
    }
    for &t in &m.faces[..skins] {
        if t[0] % 2 != 0 {
            continue;
        }
        for k in 0..3 {
            let s = &mut sums[t[k] as usize / 2];
            let [x, y, _] = m.vertices[t[(k + 1) % 3] as usize];
            s[0] += x;
            s[1] += y;
            s[2] += 1.;
        }
    }
    for (p, [x, y, n]) in m.vertices.iter_mut().step_by(2).zip(sums) {
        if n > 0. {
            p[0] = (p[0] + x / n) * 0.5;
            p[1] = (p[1] + y / n) * 0.5;
        }
    }
}
