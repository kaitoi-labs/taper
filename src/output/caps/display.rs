//! A display triangle mesh can share a planar grid with the polygon
//! writer. Keep all wall samples and constrain the edges of openings.
use super::*;

pub(in crate::output) fn refine(
    scene: &Scene,
    batch: &mut Batch,
    quality: Resolution,
    mode: Sampling,
    atlas: bool,
) {
    if quality.chord.is_none() || atlas || !matches!(mode, Sampling::Shared | Sampling::Assembly) {
        return;
    }
    // Reserve extra triangles for narrow fans. Spokes at the automatic
    // threshold average six degrees, or 7.5 with an explicit chord.
    let minimum = if quality.display { 60 } else { 48 };
    let mut users = vec![(0, None, None); batch.shapes.len()];
    let mut room = crate::mesh::MAX_TRIANGLES;
    for (p, &id) in scene.parts().iter().zip(&batch.indices) {
        let (count, solid, gradient) = &mut users[id];
        if *count == 0 {
            *solid = Some(&*p.solid);
        }
        *count += 1;
        room = room.saturating_sub(batch.shapes[id].faces.len());
        if let Some(f) = p.finish {
            // Affine colors interpolate exactly on any triangulation.
            // For one nonlinear finish per shape, transfer the old field.
            if let Some(g) = f
                .gradient
                .filter(|g| g.wave[0] != 0 || (g.axis != 2 && g.stops[0].0 != 0))
            {
                if gradient.is_some_and(|old| old != g) {
                    *solid = None;
                }
                *gradient = Some(g);
            }
            let baked = f.texture.is_some_and(|t| match t.pattern {
                crate::design::Pattern::Procedural(r) => r.shape(id).is_some(),
                _ => false,
            });
            if baked {
                *solid = None;
            }
        }
    }
    for (id, m) in batch.shapes.iter_mut().enumerate() {
        let (n, Some(solid), gradient) = users[id] else {
            continue;
        };
        if m.faces.len() < minimum {
            continue;
        }
        // Bound the number of full boundary searches for stepped parts.
        let mut planes = Vec::new();
        for &[a, b, c] in &m.faces {
            let z = m.vertices[a as usize][2];
            if z == m.vertices[b as usize][2] && z == m.vertices[c as usize][2] {
                if let Some((_, count, _)) = planes.iter_mut().find(|(h, _, _)| *h == z) {
                    *count += 1;
                } else if planes.len() < 8 {
                    let [p, q, r] = [a, b, c].map(|i| m.vertices[i as usize]);
                    planes.push((z, 1, cross(sub(q, p), sub(r, p))[2] > 0.));
                }
            }
        }
        let mut paint = Paint::default();
        paint.gradient = gradient;
        let mut changed = false;
        let mut prior = None;
        for (z, count, up) in planes {
            if !(minimum..=1600).contains(&count) {
                continue;
            }
            let before = m.faces.len();
            let end = end_kind(solid, z);
            if replace(m, z, up, room / n, end, Some(&mut paint), &mut prior) {
                room = room + before * n - m.faces.len() * n;
                changed = true;
            }
        }
        if changed {
            crate::sweep::compact(m);
            if gradient.is_some() {
                batch.paint.insert(id, paint);
            }
        }
    }
}

// Keep the same corner alignment as the polygon grid for an oval
// or a disk with other faces at its height.
fn end_kind(solid: &Solid, z: f64) -> End {
    match solid {
        Solid::Route(r)
            if matches!(r.source(), crate::sweep::route::Source::Levels(_))
                && r.outline().is_empty()
                && r.pockets.is_empty()
                && !r.open_foot() =>
        {
            let heights = (r.frame(0.)[0][2], r.frame(r.spans() as f64)[0][2]);
            if z == heights.0 || z == heights.1 {
                return End::Levels {
                    heights,
                    oval: r.crown.is_none(),
                };
            }
        }
        Solid::Revolve(r) if r.boundary.is_none() && !r.untrimmed() => {
            for ([a, h], [b, k], arc) in r.profile() {
                if arc.is_none() && h == z && k == z && (a == 0. || b == 0.) {
                    return End::Disk(a.max(b));
                }
            }
        }
        _ => {}
    }
    End::Smooth
}

fn quality(
    v: &[Point],
    faces: impl Iterator<Item = [u32; 3]>,
    degree: &mut [u32],
) -> (usize, usize, f64) {
    degree.fill(0);
    let (mut peak, mut thin, mut min) = (0, 0, 1f64);
    for tri in faces {
        for i in tri {
            let n = &mut degree[i as usize];
            *n += 1;
            peak = peak.max(*n as usize);
        }
        let (area, sides) = assembly::angle_terms(v, tri);
        let sin = area / sides;
        min = min.min(sin);
        thin += usize::from(area <= 10f64.to_radians().sin().powi(2) * sides);
    }
    (peak, thin, min)
}

pub(super) fn accept(
    m: &Mesh,
    flat: impl Fn(&[u32; 3]) -> bool,
    grid: &mut [[u32; 3]],
    multi: bool,
) -> bool {
    let mut degree = vec![0u32; m.vertices.len()];
    let (peak, thin, worst) = quality(
        &m.vertices,
        m.faces.iter().filter(|f| flat(f)).copied(),
        &mut degree,
    );
    if peak <= 12 {
        return false;
    }
    // Triangulate within each paired cell. Only change a diagonal if
    // both new triangles are well shaped and the busier corner is relieved.
    degree.fill(0);
    for tri in m.faces.iter().filter(|f| !flat(f)).chain(grid.iter()) {
        for &v in tri {
            degree[v as usize] += 1;
        }
    }
    // Perforated patches append singletons after the paired cells. The
    // disk tiler writes an odd transition first. On multiple loops, give
    // the diagonals that relieve eight-edge vertices first choice.
    let odd = if multi { 0 } else { grid.len() % 2 };
    let ceiling = degree.iter().copied().max().unwrap_or(0).min(9);
    for priority in (0..=usize::from(multi)).rev() {
        for pair in grid[odd..].as_chunks_mut::<2>().0 {
            let [a, b, c] = pair[0];
            let [x, y, d] = pair[1];
            if (a, c) != (x, y) {
                continue;
            }
            let [i, j, k, l] = [a, b, c, d].map(|v| v as usize);
            if priority > 0 {
                let relieved = usize::from(degree[i] == 8) + usize::from(degree[k] == 8);
                let added = usize::from(degree[j] == 7) + usize::from(degree[l] == 7);
                if relieved <= added || degree[j].max(degree[l]) >= ceiling {
                    continue;
                }
            } else if degree[j].max(degree[l]) >= 7
                || degree[i].max(degree[k]) < 8
                    && !pair.iter().any(|&q| assembly::thin(&m.vertices, q))
            {
                continue;
            }
            let swap = [[a, b, d], [b, c, d]];
            if cell(m, pair).is_some() && swap.iter().all(|&t| !assembly::thin(&m.vertices, t)) {
                pair.copy_from_slice(&swap);
                degree[i] -= 1;
                degree[k] -= 1;
                degree[j] += 1;
                degree[l] += 1;
            }
        }
    }
    let (new, left, angle) = quality(&m.vertices, grid.iter().copied(), &mut degree);
    new < peak
        && left <= thin
        && angle + 1e-12 >= worst
        && grid.iter().all(|f| {
            let original = f.map(|i| metres(m.vertices[i as usize]));
            check_triangle(original, original.map(rounded)).is_ok()
        })
}
