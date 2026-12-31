//! Choose OBJ-specific refinements and share the triangle budget across instances.
use super::*;
use crate::eval::Solid;
use caps::{patch, replace, End, Smooth};

pub(in crate::output) fn fill(scene: &Scene, b: &mut Batch, quality: Resolution) {
    let fixed = quality.chord.is_none();
    if fixed && quality.radial < 64 {
        return;
    }
    let free = scene.seats.is_empty() && scene.fits().is_empty();
    let independent = !fixed && free;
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
    let mut pending = Vec::new();
    let mut fans = Vec::new();
    let mut panels = Vec::new();
    for (p, &id) in scene.parts().iter().zip(&b.indices) {
        let n = std::mem::take(&mut users[id]);
        if n == 0 {
            continue;
        }
        let layered = matches!(&*p.solid, Solid::Composite(c)
            if free && b.refined[id] == Refinement::Base && c.bores.is_empty()
                && c.exit.is_none() && c.clip.is_none() && c.layered().is_some());
        let plate = match &*p.solid {
            Solid::Extrude(e) => Some((&e.boundary, false)),
            Solid::Revolve(r) if b.refined[id] == Refinement::Base => {
                r.boundary.as_deref().map(|p| (p, true))
            }
            _ => None,
        };
        // The plate solver preserves arc samples. It can also redistribute
        // faces around fixed-count holes on unconstrained extrusions.
        let m = &mut b.shapes[id];
        let next = if layered {
            plates::layered(m, spare / n)
        } else if let Some((boundary, turned)) =
            plate.filter(|(body, turned)| free && (!fixed || !turned && body.has_arcs()))
        {
            plates::improve(
                m,
                boundary,
                spare / n,
                b.refined[id] == Refinement::Plate,
                turned,
            )
        } else {
            None
        };
        if let Some(new) = next {
            spare = spare + m.faces.len() * n - new.faces.len() * n;
            *m = new;
            b.refined[id] = Refinement::Plate;
            continue;
        }
        // For perforated plates left by the regular grid solver, keep
        // all wall samples and only redistribute the two flat ends.
        if !fixed
            && (plate.is_some_and(|(body, _)| !body.tools.is_empty())
                || matches!(&*p.solid,Solid::Plate{holes,..} if !holes.is_empty()))
            && b.refined[id] == Refinement::Base
            && (128..=8192).contains(&m.faces.len())
        {
            let before = m.faces.len();
            if ends(m, spare / n, End::Perforated) {
                spare = spare + before * n - m.faces.len() * n;
                b.refined[id] = Refinement::Plate;
                continue;
            }
        }
        let mut kind = End::Smooth;
        let mut axis_only = false;
        match &*p.solid {
            Solid::Cylinder { .. } => {}
            Solid::Route(r) if r.rolled && independent => kind = End::Rolled,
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
            Solid::Route(r) if !r.open_foot() => {
                use crate::sweep::route::Source;
                // A recessed floor can differ from its declared height by
                // a rounding error. Use the same frames as the sampler.
                let heights = || (r.frame(0.)[0][2], r.frame(r.spans() as f64)[0][2]);
                if r.pockets.is_empty()
                    && (matches!(r.source(), Source::Sections(_)) || !r.outline().is_empty())
                {
                    panels.push((id, n, End::Panel(heights())));
                }
                match r.source() {
                    Source::Sections(_) => {
                        // Wall pockets can still leave the two ends intact.
                        fans.push((
                            id,
                            n,
                            End::Fan {
                                heights: heights(),
                                oval: false,
                            },
                        ));
                        if !r.pockets.is_empty() {
                            continue;
                        }
                        pending.push((id, n, End::Lobes));
                        kind = End::Corners;
                    }
                    Source::Levels(_) if r.outline().is_empty() && r.pockets.is_empty() => {
                        let heights = heights();
                        let oval = r.crown.is_none();
                        if oval {
                            fans.push((id, n, End::Fan { heights, oval }));
                        }
                        kind = End::Levels { heights, oval };
                    }
                    _ => continue,
                }
            }
            // The vent and joins on a round shell belong to its wall.
            // Both floor disks still have the original circular boundary.
            Solid::Shell(body) if body.plan().depth.is_none() => {
                pending.push((
                    id,
                    n,
                    End::Levels {
                        heights: (0., body.section(true).0),
                        oval: true,
                    },
                ));
                continue;
            }
            Solid::Revolve(body) if body.untrimmed() => {}
            Solid::Revolve(body) if body.boundary.is_none() => axis_only = true,
            _ => continue,
        }
        let m = &mut b.shapes[id];
        let before = m.faces.len();
        if matches!(kind, End::Rolled) {
            // A rolled contour may already form good quads even when its
            // individual triangles are thin. Keep the better whole mesh.
            if before > 4096 {
                continue;
            }
            let mut test = m.clone();
            if ends(&mut test, spare / n, kind)
                && plates::better(m, &test, false, false)
                && test.validate().is_ok()
            {
                *m = test;
            }
        } else {
            // Formed rims and side attachments can leave the axis disks
            // intact. Never apply the general end fill to those modified solids.
            if !axis_only {
                ends(m, spare / n, kind);
            }
            // A turned cup can meet its axis on a recessed floor. The
            // profile runs inward on a top face, outward underneath.
            if let Solid::Revolve(body) = &*p.solid {
                let mut changed = false;
                for ([a, z], [b, h], arc) in body.profile() {
                    if arc.is_none()
                        && z == h
                        && (a == 0. || b == 0.)
                        && (axis_only
                            || m.vertices.iter().any(|v| v[2] < z)
                                && m.vertices.iter().any(|v| v[2] > z))
                    {
                        let room = spare / n + before - m.faces.len();
                        changed |= replace(m, z, a > b, room, End::Disk(a.max(b)), None, &mut None);
                    }
                }
                if changed {
                    crate::sweep::compact(m);
                }
            }
        }
        spare = spare + before * n - m.faces.len() * n;
    }
    // Use only the triangles left after the standard fills. Interleaving
    // extra grids can undo a later part's refinement on dense assemblies.
    // Keep existing cap and fan grids ahead of additional panel strips.
    for (id, n, kind) in pending.into_iter().chain(fans).chain(panels) {
        let m = &mut b.shapes[id];
        let before = m.faces.len();
        ends(m, spare / n, kind);
        spare = spare + before * n - m.faces.len() * n;
    }
}

fn ends(m: &mut Mesh, mut room: usize, kind: End) -> bool {
    let (low, high) = if let End::Levels { heights, .. }
    | End::Fan { heights, .. }
    | End::Panel(heights) = kind
    {
        heights
    } else {
        m.vertices
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(p[2]), hi.max(p[2]))
            })
    };
    let mut changed = false;
    let mut prior = None;
    for (z, up) in [(low, false), (high, true)] {
        let before = m.faces.len();
        if replace(m, z, up, room, kind, None, &mut prior) {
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
        patch(&ids, &mut xy, &mut grid, up, Smooth::Average(16))?;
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

// Fill an intact circular pocket on its own plane. The outside cap
// solver cannot treat multiple floors at the same height as one loop.
pub(super) fn floors(
    m: &mut Mesh,
    body: &crate::turn::prism::Boundary,
    limit: usize,
) -> Option<()> {
    let (lo, hi) = body.z_range();
    let start = m.vertices.len();
    for face in &body.faces {
        let (Some(up), [edges]) = (face.cap, face.rings.as_slice()) else {
            continue;
        };
        let edge = edges.first()?;
        let [x, y] = edge.center;
        let [a, b, z] = edge.a;
        if z <= lo
            || z >= hi
            || edges
                .iter()
                .any(|e| e.angle == 0. || e.center != edge.center)
        {
            continue;
        }
        let r = (a - x).hypot(b - y);
        let on = |[u, v, w]: Point| w == z && ((u - x).hypot(v - y) - r).abs() < 1e-8 * r;
        let mut ring: Vec<_> = m.vertices[..start]
            .iter()
            .enumerate()
            .filter_map(|(i, &p)| on(p).then_some(i as u32))
            .collect();
        let n = ring.len();
        if !(16..=256).contains(&n) {
            continue;
        }
        let angle = |k: u32| {
            let [u, v, _] = m.vertices[k as usize];
            (v - y).atan2(u - x)
        };
        ring.sort_by(|&i, &j| angle(i).total_cmp(&angle(j)));
        if !up {
            ring.reverse()
        }
        let before = m.faces.len();
        m.faces
            .retain(|t| !t.iter().all(|&i| on(m.vertices[i as usize])));
        if before - m.faces.len() != n - 2 {
            return None;
        }
        patch(
            &ring,
            &mut m.vertices,
            &mut m.faces,
            up,
            Smooth::Average(16),
        )?;
        if m.faces.len() > limit {
            return None;
        }
    }
    (m.vertices.len() > start).then_some(())
}
