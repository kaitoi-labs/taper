//! Common planar meshing for polygon and display output. Work in local
//! coordinates, before placement, reflection and UV charting.
//! Each replacement preserves the boundary and validates winding and area.
use super::*;
use crate::eval::Solid;
mod display;
mod fans;
mod graded;
mod grid;
mod lobes;
mod paint;
mod panels;
mod prune;
mod rect;
mod relax;
mod rows;
pub(super) use display::refine;
use grid::emit;
pub(super) use grid::{patch, Smooth};
pub(super) use paint::Paint;

#[derive(Clone, Copy)]
pub(super) enum End {
    Smooth,
    Perforated,
    Disk(f64),
    Levels { heights: (f64, f64), oval: bool },
    Rolled,
    Corners,
    Lobes,
    Panel((f64, f64)),
    Fan { heights: (f64, f64), oval: bool },
}

// Follow the boundary in the direction opposite the side wall.
// Multiple loops need constrained spacing instead of a single disk grid.
pub(super) fn replace(
    m: &mut Mesh,
    z: f64,
    up: bool,
    room: usize,
    kind: End,
    display: Option<&mut Paint>,
    prior: &mut Option<graded::Plan>,
) -> bool {
    let for_glb = display.is_some();
    let perforated = matches!(kind, End::Perforated);
    // A recessed floor can share its height with a separate land.
    // Only the axis and the original profile ring belong to a disk fan.
    let on_cap = |[x, y, h]: Point| {
        h == z
            && match kind {
                End::Disk(r) => {
                    (x == 0. && y == 0.) || (x * x + y * y - r * r).abs() <= r * r * 1e-12
                }
                _ => true,
            }
    };
    let flat = |f: &[u32; 3]| f.iter().all(|&i| on_cap(m.vertices[i as usize]));
    let mut edges = Vec::new();
    let mut count = 0;
    for f in &m.faces {
        if flat(f) {
            count += 1;
            continue;
        }
        for i in 0..3 {
            let (a, b) = (f[i], f[(i + 1) % 3]);
            if on_cap(m.vertices[a as usize]) && on_cap(m.vertices[b as usize]) {
                edges.push((b, a))
            }
        }
    }
    // At 36 spokes the mean tip angle is already 10 degrees (thin).
    // Bound the strip grid and skip previously tiled ends.
    if matches!(kind, End::Panel(_))
        && (!(36..=128).contains(&count) || count != edges.len() || !count.is_multiple_of(2))
    {
        return false;
    }
    if matches!(kind, End::Fan { .. }) {
        if !fans::prepare(&mut edges, count, &m.faces, flat) {
            return false;
        }
    } else {
        let max_edges = if for_glb || perforated { 1536 } else { 1024 };
        if !(12..=max_edges).contains(&edges.len())
            || count == 0
            || matches!(kind, End::Disk(_)) && count != edges.len()
        {
            return false;
        }
        edges.sort_unstable();
    }
    let n = edges.len();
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
    if v != first || edges.windows(2).any(|e| e[0].0 == e[1].0) {
        return false;
    }
    let multi = ring.len() != n;
    if perforated && !multi {
        return false;
    }
    if multi {
        if !(for_glb || perforated)
            || display.as_ref().is_some_and(|p| p.gradient.is_some())
            || count < n
            || count > n + 64
        {
            return false;
        }
        // Every vertex must have one incoming and one outgoing wall edge.
        // The spacer keeps these loops intact, including openings.
        ring = edges.iter().map(|e| e.0).collect();
        edges.sort_unstable_by_key(|e| e.1);
        if edges.iter().map(|e| e.1).ne(ring.iter().copied()) {
            return false;
        }
    } else if for_glb && (count > 512 || count != n && count + 2 != n) {
        return false;
    }
    let start = m.vertices.len();
    let mut grid = Vec::new();
    // Closed oriented loops, positive triangles and unchanged area are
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
    if matches!(kind, End::Rolled) && !contour {
        return false;
    }
    let refined = count > n
        && (65..=128).contains(&n)
        && m.faces
            .iter()
            .any(|t| flat(t) && assembly::thin(&m.vertices, *t));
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
    let center = if matches!(
        kind,
        End::Corners | End::Lobes | End::Panel(_) | End::Levels { .. }
    ) {
        // Keep existing grids. Only a complete center fan is eligible.
        let Some(&center) = m
            .faces
            .iter()
            .find(|f| flat(f))
            .and_then(|f| f.iter().find(|v| !ring.contains(v)))
        else {
            return false;
        };
        if count != n
            || !m
                .faces
                .iter()
                .filter(|f| flat(f))
                .all(|f| f.contains(&center))
        {
            return false;
        }
        matches!(kind, End::Corners | End::Lobes).then_some(center)
    } else {
        None
    };
    if multi {
        if graded::fill(m, &ring, &mut grid, on_cap, up, count + room.min(n), prior).is_none() {
            return false;
        }
    } else if count == n
        && (84..240).contains(&n)
        && display.as_ref().is_some_and(|p| p.gradient.is_some())
    {
        // Nonlinear color can require more samples near the center.
        if patch(&ring, &mut m.vertices, &mut grid, up, Smooth::Oval).is_none()
            || !clean(m, &grid, false)
        {
            m.vertices.truncate(start);
            return false;
        }
    } else if matches!(kind, End::Panel(_)) {
        if panels::fill(&ring, m, &mut grid, up).is_none() || !clean(m, &grid, false) {
            m.vertices.truncate(start);
            return false;
        }
    } else if let End::Fan { oval, .. } = kind {
        let valid = if oval {
            rect::fill(&ring, &mut m.vertices, &mut grid, up, true)
        } else {
            let (offset, mode) = fans::align(&ring, &m.vertices);
            ring.rotate_left(offset);
            patch(&ring, &mut m.vertices, &mut grid, up, mode)
        };
        if valid.is_none() || !clean(m, &grid, false) {
            m.vertices.truncate(start);
            return false;
        }
    } else if matches!(kind, End::Levels { oval: true, .. }) {
        // Each quarter of an oval has the same sample count. Start
        // between the extrema so the core follows the section axes.
        ring.rotate_left(n / 8);
        if n > 512
            || !n.is_multiple_of(4)
            || patch(&ring, &mut m.vertices, &mut grid, up, Smooth::Oval).is_none()
            || !clean(m, &grid, false)
        {
            m.vertices.truncate(start);
            return false;
        }
    } else if let Some(center) = center {
        if matches!(kind, End::Lobes) {
            let origin = m.vertices[center as usize];
            if lobes::fill(&ring, &mut m.vertices, &mut grid, origin, up).is_none()
                || !clean(m, &grid, false)
            {
                m.vertices.truncate(start);
                return false;
            }
        } else if rect::corners(m, &ring, &mut grid).is_none() {
            m.vertices.truncate(start);
            grid.clear();
            // Round ends of section lofts can have fluted walls. Only fit
            // the planar rim and keep every sample shared with the wall.
            let radius2 = |i: u32| {
                let d = sub(m.vertices[i as usize], m.vertices[center as usize]);
                dot(d, d)
            };
            let r2 = radius2(ring[0]);
            if !(32..=512).contains(&n)
                || ring.iter().any(|&i| (radius2(i) - r2).abs() > r2 * 1e-6)
                || patch(&ring, &mut m.vertices, &mut grid, up, Smooth::Average(16)).is_none()
                || !clean(m, &grid, false)
            {
                m.vertices.truncate(start);
                return false;
            }
        }
    } else {
        let attempt = |ring: &[u32], m: &mut Mesh, grid: &mut Vec<[u32; 3]>, smoothing| {
            m.vertices.truncate(start);
            grid.clear();
            // The core grows quadratically. Use only the bounded fill on dense rims.
            n <= 512 && patch(ring, &mut m.vertices, grid, up, smoothing).is_some()
        };
        let radial = attempt(&ring, m, &mut grid, Smooth::Average(16));
        if !radial || !clean(m, &grid, false) {
            let retry = radial.then(|| (m.vertices[start..].to_vec(), std::mem::take(&mut grid)));
            let mut valid = radial
                && attempt(&ring, m, &mut grid, Smooth::Average(64))
                && clean(m, &grid, false);
            if !valid && radial && n > 128 && n % 2 == 1 {
                // Move the odd transition away from a cluster of short edges.
                ring.rotate_left(n / 8);
                valid = attempt(&ring, m, &mut grid, Smooth::Average(96)) && clean(m, &grid, false);
            }
            if !valid && (count == n || contour || refined) {
                m.vertices.truncate(start);
                grid.clear();
                valid = rect::fill(&ring, &mut m.vertices, &mut grid, up, contour || refined)
                    .is_some()
                    && (!(contour || radial || refined) || clean(m, &grid, true));
            }
            // Align the grid corners between the axes of crowned profiles.
            // On a turned disk try the original grid before adding a row.
            if !valid && (count >= n || radial) && n <= 512 {
                let even = n.is_multiple_of(2);
                let loft = even && matches!(kind, End::Levels { .. });
                if !loft {
                    valid = attempt(&ring, m, &mut grid, Smooth::Balance) && clean(m, &grid, false);
                }
                if !valid && (loft || even && matches!(kind, End::Disk(_))) {
                    ring.rotate_left(n / 8);
                    let fit = if loft { Smooth::Fitted } else { Smooth::Border };
                    valid = attempt(&ring, m, &mut grid, fit) && clean(m, &grid, false);
                    ring.rotate_right(n / 8);
                }
            }
            if !valid {
                m.vertices.truncate(start);
                grid.clear();
                if let Some((points, faces)) = retry {
                    m.vertices.extend(points);
                    grid = faces;
                } else if !(count == n || contour)
                    || graded::fill(m, &ring, &mut grid, on_cap, up, room + count, &mut None)
                        .is_none()
                {
                    return false;
                }
            }
        }
    }
    if grid.len() > room + count
        || for_glb
            && !display::accept(
                m,
                |f| f.iter().all(|&i| on_cap(m.vertices[i as usize])),
                &mut grid,
                multi,
            )
        || grid
            .iter()
            .map(|f| area(&m.vertices, f))
            .try_fold(0., |sum, a| (a > 0.).then_some(sum + a))
            .is_none_or(|sum| (sum - before).abs() > before * 1e-9)
    {
        m.vertices.truncate(start);
        return false;
    }
    if display.is_some_and(|paint| {
        paint
            .transfer(m, &ring, start, &grid, |f| {
                f.iter().all(|&i| on_cap(m.vertices[i as usize]))
            })
            .is_none()
    }) {
        m.vertices.truncate(start);
        return false;
    }
    m.faces
        .retain(|f| !f.iter().all(|&i| on_cap(m.vertices[i as usize])));
    m.faces.extend(grid);
    true
}

pub(super) fn mix(a: Point, b: Point, t: f64) -> Point {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}
