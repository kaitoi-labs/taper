//! Preserve height rows on closely spaced rails when skipping a station
//! leaves narrow transition triangles on a spline wall.
use super::*;
use crate::{output::assembly::thin, sweep::route::Route};

// A true rail cell spans two distinct height stations.
pub(super) fn cell(m: &Mesh, faces: &[[u32; 3]], warp: f64) -> Option<[u32; 4]> {
    let q = join(m, faces, false, warp)?;
    let [a, b, c, d] = q.map(|i| m.vertices[i as usize][2]);
    (a != c && ((a == b && c == d) || (a == d && b == c))).then_some(q)
}

// On a twisted cell the fourth corner can miss the first triangle's
// plane by more than the actual difference between the two splits.
// Project along the common normal of the diagonals. In a convex
// projection the maximum difference occurs where they cross.
pub(super) fn fixed(m: &Mesh, faces: &[[u32; 3]]) -> Option<[u32; 4]> {
    use crate::mesh::{cross, dot, sub};
    let q = cell(m, faces, 2. * QUAD_WARP)?;
    // Preserve the next existing pair if this is a transition triangle.
    if faces.len() > 2 && join(m, &faces[1..], false, QUAD_WARP).is_some() {
        return None;
    }
    let p = q.map(|i| m.vertices[i as usize]);
    let n = cross(sub(p[2], p[0]), sub(p[3], p[1]));
    let gap = dot(n, sub(p[1], p[0])).abs();
    // join has checked all four oriented corner normals. Their sum
    // is parallel to n, so the projected polygon is strictly convex.
    (gap <= QUAD_WARP * dot(n, n).sqrt()).then_some(q)
}

fn walls(m: &Mesh, warp: f64) -> (u64, u64, u64) {
    let (mut bad, mut tris, mut quads) = (0, 0, 0);
    for [a, b, c, d] in faces(m, false, Rows::Adaptive(warp)) {
        let z = |i: u32| m.vertices[i as usize][2];
        if z(a) == z(b) && z(a) == z(c) {
            continue;
        }
        if a == d {
            bad += u64::from(thin(&m.vertices, [a, b, c]));
            tris += 1
        } else {
            quads += 1
        }
    }
    (bad, tris, quads)
}

pub(super) fn improve(
    old: &Mesh,
    r: &Route,
    q: Resolution,
    room: usize,
    minimum: &[usize],
) -> Option<Mesh> {
    let sag = q.adaptive?;
    let (thin_count, old_tris, old_quads) = walls(old, sag * 0.5);
    if thin_count == 0 {
        return None;
    }
    // Add at most one extra face per four original triangles.
    // The global allowance already accounts for repeated placements.
    let mut m = r
        .spline_mesh(q.radial, Some(sag), Sampling::FullRails, minimum)
        .ok()?;
    if m.faces.len() > old.faces.len() + room.min(old.faces.len() / 4) {
        return None;
    }
    // Compaction preserves order. A different sampling grade or a
    // changed end layout must not displace any original sample.
    let mut points = m.vertices.iter();
    if !old.vertices.iter().all(|p| points.any(|q| p == q)) {
        return None;
    }
    // Both diagonals of each complete rail cell use the same spline bound.
    // Only flip if the alternate split clears the angle floor on both sides.
    let v = &m.vertices;
    for pair in m.faces.as_chunks_mut::<2>().0 {
        let [a, b, d] = pair[0];
        let [x, c, y] = pair[1];
        if x != b || d != y || v[a as usize][2] == v[c as usize][2] {
            break;
        }
        let alt = [[a, b, c], [a, c, d]];
        if pair.iter().any(|&f| thin(v, f)) && !alt.iter().any(|&f| thin(v, f)) {
            *pair = alt;
        }
    }
    let (bad, left, quads) = walls(&m, sag * 0.5);
    // Restoring the complete spline rows may leave a few unavoidable
    // corners. Only trade extra samples for substantially cleaner rows.
    if bad != 0 && (bad * 2 > thin_count || left * 4 > old_tris * 3)
        || left * old_quads > quads * old_tris
        || (m.volume() / r.volume - 1.).abs() > 0.0048
    {
        return None;
    }
    m.validate().ok()?;
    Some(m)
}
