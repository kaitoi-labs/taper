//! Preserve height rows on closely spaced rails when skipping a station
//! leaves narrow transition triangles on a spline wall.
use super::*;
use crate::{output::assembly::thin, sweep::route::Route};

fn walls(m: &Mesh, warp: f64) -> (u64, u64, u64) {
    let (mut bad, mut tris, mut quads) = (0, 0, 0);
    for [a, b, c, d] in faces(m, false, warp) {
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
    if bad != 0
        || left * old_quads > quads * old_tris
        || (m.volume() / r.volume - 1.).abs() > 0.0048
    {
        return None;
    }
    m.validate().ok()?;
    Some(m)
}
