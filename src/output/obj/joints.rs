//! Coincident spline ends can share columns without joining their solids.
use super::*;
use crate::{eval::Solid, sweep::route::Route, turn::radial::key};

fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

// Compare all four control points of each arc in world coordinates.
// Only identically ordered profiles qualify. Collect connected groups
// before sampling so a thin spacer agrees with both its neighbors.
pub(super) fn align(
    scene: &Scene,
    b: &mut Batch,
    q: Resolution,
    users: &[usize],
    spare: &mut usize,
) -> BTreeMap<usize, Vec<usize>> {
    let mut shared = BTreeMap::new();
    let Some(sag) = q.adaptive else {
        return shared;
    };
    let mut ends = BTreeMap::new();
    let mut parent: Vec<_> = (0..users.len()).collect();
    let mut routes = BTreeMap::new();
    for (p, &id) in scene.parts().iter().zip(&b.indices) {
        let Solid::Route(r) = &*p.solid else {
            continue;
        };
        if !r.is_spline() || !r.pockets.is_empty() || r.core != 0. {
            continue;
        }
        routes.insert(id, r);
        for level in [0, r.spans()] {
            let edge = |r: &Route, j: usize, i: usize, part: &Instance| {
                r.transverse(i, j, 0).map(|v| key(placed(part, v)))
            };
            let low = level == 0;
            let start = (r.corners.len(), edge(r, 0, level, p));
            if let Some(&(other, s, k, t)) = ends.get(&(start, !low)) {
                if (1..r.corners.len()).all(|j| edge(r, j, level, p) == edge(s, j, k, t)) {
                    let a = root(&mut parent, id);
                    parent[a] = root(&mut parent, other);
                }
            }
            ends.insert((start, low), (id, r, level, p));
        }
    }
    let mut groups: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for (i, r) in routes {
        groups.entry(root(&mut parent, i)).or_default().push((i, r));
    }
    'group: for members in groups.values().filter(|m| m.len() > 1) {
        let mut counts = vec![0; members[0].1.corners.len()];
        let local: Vec<_> = members.iter().map(|(_, r)| r.column_counts(sag)).collect();
        for row in &local {
            for (a, &n) in counts.iter_mut().zip(row) {
                *a = (*a).max(n);
            }
        }
        // Restrict the retry to local changes. A wholesale resampling
        // can disrupt an already regular grid far from the contact.
        if counts.iter().sum::<usize>() > 128
            || local.iter().any(|row| {
                row.iter().zip(&counts).filter(|(a, b)| a != b).count() * 3 > counts.len()
            })
        {
            continue;
        }
        let mut budget = *spare;
        let mut pending = Vec::new();
        for (&(id, r), row) in members.iter().zip(local) {
            let old = &b.shapes[id];
            // A previous retry may have picked a finer grade. Never
            // replace it with counts derived from the initial grade.
            let z = old
                .vertices
                .iter()
                .map(|p| p[2])
                .fold(f64::INFINITY, f64::min);
            let rim = old
                .faces
                .iter()
                .filter(|f| {
                    f.iter()
                        .filter(|&&i| old.vertices[i as usize][2] == z)
                        .count()
                        == 2
                })
                .count();
            if rim != row.iter().sum::<usize>() {
                continue 'group;
            }
            if row == counts {
                continue;
            }
            let Ok(m) = r.spline_mesh(q.radial, Some(sag), Sampling::Shared, &counts) else {
                continue 'group;
            };
            if m.faces.len() > old.faces.len() + (budget / users[id]).min(old.faces.len() / 2)
                || (m.volume() / r.volume - 1.).abs() > 0.0048
                || m.validate().is_err()
            {
                continue 'group;
            }
            budget += users[id] * old.faces.len();
            budget -= users[id] * m.faces.len();
            pending.push((id, m));
        }
        // Apply an entire group or retain all original meshes.
        *spare = budget;
        for (id, m) in pending {
            b.shapes[id] = m;
            shared.insert(id, counts.clone());
        }
    }
    shared
}
