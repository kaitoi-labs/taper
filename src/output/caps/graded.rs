//! Very uneven or deeply recessed rims can fold a four-sided grid.
//! Reuse the prism sampler on the affected planar patch alone.
use super::obj::plates;
use super::*;
use std::collections::HashMap;

// One candidate per solid, local to one export. Compare the input
// triangles in XY, including the winding and connectivity of every hole.
// An edited rim, a new diagonal or a different ordering is a cache miss.
pub(in crate::output) struct Plan {
    input: Vec<[u32; 3]>,
    rim: usize,
    mesh: Mesh,
}
impl Plan {
    fn apply(&self, cap: &mut Mesh) -> Option<()> {
        let n = self.rim;
        if cap.vertices.len() != n || cap.faces.len() != self.input.len() {
            return None;
        }
        let mut map = vec![u32::MAX; n];
        let mut seen = vec![false; n];
        for (a, b) in self.input.iter().zip(&cap.faces) {
            for (&i, &j) in a.iter().zip(b.iter().rev()) {
                let k = i as usize;
                if self.mesh.vertices[k][..2] != cap.vertices[j as usize][..2]
                    || (map[k] != u32::MAX && map[k] != j)
                    || (map[k] == u32::MAX && std::mem::replace(&mut seen[j as usize], true))
                {
                    return None;
                }
                map[k] = j;
            }
        }
        if seen.contains(&false) {
            return None;
        }
        let h = cap.vertices[0][2];
        cap.vertices
            .extend(self.mesh.vertices[n..].iter().map(|&[x, y, _]| [x, y, h]));
        cap.faces.clear();
        cap.faces.extend(
            self.mesh
                .faces
                .iter()
                .map(|&[a, b, c]| [c, b, a].map(|i| map.get(i as usize).copied().unwrap_or(i))),
        );
        Some(())
    }
}

pub(super) fn fill(
    m: &mut Mesh,
    ring: &[u32],
    grid: &mut Vec<[u32; 3]>,
    on_cap: impl Fn(Point) -> bool,
    up: bool,
    limit: usize,
    prior: &mut Option<Plan>,
) -> Option<()> {
    let n = ring.len();
    let mut cap = Mesh::default();
    let mut ids = HashMap::new();
    for &i in ring {
        ids.insert(i, cap.vertices.len() as u32);
        cap.vertices.push(m.vertices[i as usize]);
    }
    for face in &m.faces {
        if face.iter().all(|&i| on_cap(m.vertices[i as usize])) {
            let mut tri = [0; 3];
            for (t, &i) in tri.iter_mut().zip(face) {
                *t = *ids.entry(i).or_insert_with(|| {
                    cap.vertices.push(m.vertices[i as usize]);
                    cap.vertices.len() as u32 - 1
                });
            }
            cap.faces.push(tri);
        }
    }
    if cap.vertices.len() > n + 1 {
        return None;
    }
    let original = plates::scan(&cap, false, |_| {});
    if original.peak < 12 || original.thin == 0 {
        return None;
    }
    let before = cap.faces.len();
    // Restrict the extra pass to multiple loops without any pre-existing
    // interior points. A partial triangle budget must never seed a reuse.
    let multi = cap.vertices.len() == n && before >= n;
    let share = multi && limit >= before + n;
    let hit = share
        && prior
            .as_ref()
            .is_some_and(|last| last.apply(&mut cap).is_some());
    let input = (share && !hit).then(|| cap.faces.clone());
    // Large fans dominated by acute corners use the gentler split threshold
    // to avoid spending the entire budget on the first row of openings.
    let crowded = multi && original.peak >= 64 && original.thin * 10 >= before * 9;
    if !hit {
        use crate::turn::prism::{space_cap, Spacing};
        let spacing = if crowded {
            Spacing::Open { boundary: n }
        } else {
            Spacing::End { boundary: n }
        };
        space_cap(&mut cap, 0, up, limit.min(n * 5), spacing)?;
    }
    let valid = |q: &plates::Quality, size: usize| {
        q.peak < original.peak
            && q.thin < original.thin
            && q.worst_thin <= original.worst_thin + 1e-12
            && q.tris * before <= original.tris * size
    };
    let mut polys = Vec::new();
    let base = plates::scan(&cap, true, |q| polys.push(q));
    if !valid(&base, cap.faces.len()) {
        return None;
    }
    let spaced = cap.faces.len();
    if !hit && multi && cap.vertices.len() > n {
        let old = cap.faces.clone();
        prune::reduce(&mut cap, n, up);
        if cap.faces.len() < old.len() {
            let mut trial = Vec::new();
            let next = plates::scan(&cap, true, |q| trial.push(q));
            if next.peak <= base.peak
                && next.thin <= base.thin
                && next.worst_thin <= base.worst_thin + 1e-12
                && next.busy <= base.busy
                && valid(&next, cap.faces.len())
            {
                polys = trial;
            } else {
                cap.faces = old;
            }
        }
    }
    // Write the selected diagonals consecutively, without changing the
    // pairing or the normal indices on any of the surrounding wall cells.
    let first = m.vertices.len();
    let id = |i: u32| {
        if (i as usize) < n {
            ring[i as usize]
        } else {
            (first + i as usize - n) as u32
        }
    };
    let mut rest = Vec::new();
    for q in polys {
        let [a, b, c, d] = q.map(id);
        if a == d {
            rest.push([a, b, c]);
        } else {
            grid.extend([[a, b, c], [a, c, d]]);
        }
    }
    grid.extend(rest);
    m.vertices.extend_from_slice(&cap.vertices[n..]);
    if let Some(input) = input {
        // Preserve independent pairings if spacing saved no points or left
        // thin corners. Crowded patches share the coarser layout directly.
        if crowded
            || (cap.faces.len() < spaced
                && base.thin == 0
                && base.peak <= 12
                && cap.faces.iter().all(|&f| !assembly::thin(&cap.vertices, f)))
        {
            *prior = Some(Plan {
                input,
                mesh: cap,
                rim: n,
            });
        }
    }
    Some(())
}
