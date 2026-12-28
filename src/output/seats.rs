//! A full turned wall and a cut made in a separate extrusion can have
//! different local chord counts. Reuse the shared angular grid at that cut.
use super::*;
use crate::{eval::Solid, turn::prism::Seat};
use std::f64::consts::{FRAC_PI_2, TAU};

// Preserve all trim endpoints, also for reversed and quarter-turned instances.
// Equal subdivision between adjacent ends never exceeds the original chord.
fn directions(mut knots: Vec<f64>, n: usize) -> Option<Vec<f64>> {
    knots.extend((0..=4).map(|k| k as f64 * FRAC_PI_2));
    knots.sort_unstable_by(f64::total_cmp);
    knots.dedup_by(|b, a| (*b - *a).abs() < 1e-9);
    let mut angles = Vec::new();
    for pair in knots.windows(2) {
        let span = pair[1] - pair[0];
        let count = span * n as f64 / TAU;
        if count < 0.05 {
            return None;
        }
        let m = (count - 1e-9).ceil() as usize;
        if angles.len() + m > 512 {
            return None;
        }
        angles.extend((0..m).map(|k| pair[0] + span * k as f64 / m as f64));
    }
    Some(angles)
}

pub(super) fn align(
    scene: &Scene,
    batch: &mut Batch,
    q: Resolution,
    mode: Sampling,
    keep_print: bool,
) {
    if !scene.fits().is_empty()
        || !scene
            .parts()
            .iter()
            .any(|p| matches!(&*p.solid,Solid::Extrude(body) if body.boundary.has_arcs()))
    {
        return;
    }
    // Explicit attachments already have a coordinated support mesh. A
    // cylindrical footprint generated for a mount is not a separate bore.
    let mut reserved = vec![false; batch.shapes.len()];
    if !scene.seats.is_empty() {
        let paths: std::collections::BTreeSet<_> = scene
            .seats
            .iter()
            .flat_map(|s| [&s.host, &s.base])
            .collect();
        for (p, &id) in scene.parts().iter().zip(&batch.indices) {
            reserved[id] |= paths.contains(&p.path);
        }
    }
    let mut walls = BTreeMap::<i64, Vec<_>>::new();
    let key = |r: f64| (r * 1e6).round() as i64;
    for (p, &id) in scene.parts().iter().zip(&batch.indices) {
        if reserved[id] {
            continue;
        }
        let mut record = |r: f64, a: f64, b: f64| {
            if b > a {
                walls.entry(key(r)).or_default().push((p, id, r, a, b));
            }
        };
        match &*p.solid {
            Solid::Cylinder { radius, height } => record(*radius, 0., *height),
            Solid::Revolve(body) if body.untrimmed() => {
                for (a, b, c) in body.profile() {
                    if c.is_none() && a[0] == b[0] {
                        record(a[0], a[1], b[1]);
                    }
                }
            }
            _ => {}
        }
    }
    if walls.is_empty() {
        return;
    }
    let mut budget = crate::mesh::MAX_TRIANGLES;
    let mut remaining = budget;
    let mut users = vec![vec![]; batch.shapes.len()];
    for (p, &id) in scene.parts().iter().zip(&batch.indices) {
        users[id].push(p);
        remaining = remaining.saturating_sub(batch.shapes[id].faces.len());
    }
    let mut links = BTreeMap::new();
    let mut breaks = BTreeMap::new();
    for (i, group) in users.iter().enumerate() {
        if reserved[i] {
            continue;
        }
        let Some(first) = group.first() else { continue };
        let Solid::Extrude(body) = &*first.solid else {
            continue;
        };
        body.boundary.bores(|[x, y], r, lo, hi, ends| {
            let Some(shafts) = walls.get(&key(r)) else {
                return;
            };
            for p in group {
                for &(s, j, radius, a, b) in shafts {
                    if budget == 0 {
                        return;
                    }
                    budget -= 1;
                    // Quarter turns and reflections preserve the phase of the grid.
                    if (r - radius).abs() > 1e-8
                        || dot(p.frame.axes[2], s.frame.axes[2]).abs() < 1. - 1e-14
                        || !p.frame.axes[..2]
                            .iter()
                            .any(|&axis| dot(axis, s.frame.axes[0]).abs() > 1. - 1e-14)
                    {
                        continue;
                    }
                    let offset = sub(placed(s, [0., 0., 0.]), placed(p, [x, y, 0.]));
                    if p.frame.axes[..2]
                        .iter()
                        .any(|&v| dot(v, offset).abs() > 1e-8)
                    {
                        continue;
                    }
                    let z = dot(offset, p.frame.axes[2]);
                    let sign = dot(p.frame.axes[2], s.frame.axes[2]);
                    let (u, v) = (z + a * sign, z + b * sign);
                    if u.max(v).min(hi) > u.min(v).max(lo) + 1e-8 {
                        let key = (i, x.to_bits(), y.to_bits(), key(r));
                        links.entry(key).or_insert((j, [x, y], r));
                        let (_, _, copies, cuts) =
                            breaks.entry(j).or_insert((radius, a, false, Vec::new()));
                        *copies |=
                            (0..2).any(|k| dot(p.frame.axes[k], s.frame.axes[k]) < 1. - 1e-14);
                        if cuts.len() > 4096 {
                            budget = 0;
                            return;
                        }
                        for [dx, dy] in ends {
                            let t = dy.abs().atan2(dx.abs());
                            if t.min(FRAC_PI_2 - t) > 1e-9 {
                                cuts.push(dy.atan2(dx).rem_euclid(TAU));
                            }
                        }
                    }
                }
            }
        });
        if budget == 0 {
            return;
        }
    }
    // Only install a complete set of validated meshes.
    let mut staged = Vec::new();
    let mut rays = BTreeMap::new();
    for (j, (r, z, copies, mut cuts)) in breaks {
        if cuts.is_empty() {
            continue;
        }
        let n = batch.shapes[j]
            .vertices
            .iter()
            .filter(|&&[x, y, h]| (h - z).abs() < 1e-8 && (x.hypot(y) - r).abs() < 1e-8)
            .count();
        if n < 12 {
            return;
        }
        if copies {
            let source = std::mem::take(&mut cuts);
            for t in source {
                let d = t.rem_euclid(FRAC_PI_2);
                for k in 0..4 {
                    cuts.extend([k as f64 * FRAC_PI_2 + d, (k + 1) as f64 * FRAC_PI_2 - d]);
                }
            }
        }
        let Some(angles) = directions(cuts, n) else {
            return;
        };
        let local = Resolution {
            radial: n,
            adaptive: if mode == Sampling::Assembly {
                q.chord
            } else {
                q.adaptive
            },
            ..q
        };
        let Ok(mesh) = crate::mesh::sampled_on(&users[j][0].solid, local, mode, &angles) else {
            return;
        };
        staged.push((j, mesh));
        rays.insert(j, Arc::<[f64]>::from(angles));
    }
    let mut seats = BTreeMap::new();
    for ((i, _, _, _), (j, center, radius)) in links {
        let angles = rays.get(&j).cloned().unwrap_or_default();
        if !angles.is_empty()
            || mode == Sampling::Shared && q.adaptive.is_some() && q.for_radius(radius) < q.radial
        {
            seats.entry(i).or_insert_with(Vec::new).push(Seat {
                center,
                radius,
                angles,
            });
        }
    }
    for (i, grid) in seats {
        let Solid::Extrude(body) = &*users[i][0].solid else {
            return;
        };
        let Some(next) = body.boundary.matched_mesh(q, &grid, mode) else {
            return;
        };
        if next.validate().is_err() {
            return;
        }
        staged.push((i, next));
    }
    for (i, mesh) in &staged {
        let cost = mesh
            .faces
            .len()
            .saturating_sub(batch.shapes[*i].faces.len())
            * users[*i].len();
        if cost > remaining {
            return;
        }
        remaining -= cost;
    }
    for (i, mesh) in staged {
        // The OBJ writer may pair remaining triangles on these new caps.
        batch.refined[i] = Refinement::Plate;
        let previous = std::mem::replace(&mut batch.shapes[i], mesh);
        if keep_print {
            batch.print.entry(i).or_insert(previous);
        }
    }
}
