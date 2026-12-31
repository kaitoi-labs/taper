//! Keep dense runs local when long straight edges separate them.
//! All added samples are inside the cap, never on a shared wall.
use super::*;

pub(super) fn fill(ring: &[u32], m: &mut Mesh, out: &mut Vec<[u32; 3]>, up: bool) -> Option<()> {
    let n = ring.len();
    let half = n / 2;
    let lengths: Vec<_> = (0..n)
        .map(|i| {
            let d = sub(
                m.vertices[ring[i] as usize],
                m.vertices[ring[(i + 1) % n] as usize],
            );
            dot(d, d).sqrt()
        })
        .collect();
    let long = 2. * lengths.iter().sum::<f64>() / n as f64;
    let mut split: Vec<_> = (0..n).filter(|&i| lengths[i] > long).collect();
    // An odd number of chords on a curved end can leave a short
    // axis-aligned segment at its tip. It is part of the curve.
    if let Some((sides, core)) = rect::sides(m, ring).filter(|(sides, _)| {
        sides.as_slice() == split
            && n.is_multiple_of(4)
            && (1..4).all(|i| sides[i] == sides[0] + i * (n / 4))
    }) {
        return corners(ring, &mut m.vertices, out, up, sides, core);
    }
    // The two longest dense runs must match across the panel.
    split.push(split.first()? + n);
    let pair = split.windows(2).max_by_key(|p| p[1] - p[0])?;
    let (s, e) = (pair[0], pair[1]);
    let arc = e - s - 1;
    if arc <= half / 2
        || arc >= half
        || (s..=e).any(|i| (lengths[i % n] > long) != (lengths[(i + half) % n] > long))
    {
        return None;
    }
    ends(ring, &mut m.vertices, out, up, s + 1, arc)
}

fn insert(v: &mut Vec<Point>, a: u32, b: u32, t: f64) -> u32 {
    v.push(mix(v[a as usize], v[b as usize], t));
    v.len() as u32 - 1
}

fn quad(out: &mut Vec<[u32; 3]>, [a, b, c, d]: [u32; 4]) {
    out.extend([[a, b, c], [a, c, d]]);
}

// The four quarter turns meet the central rectangle at its corners.
// For an odd number of chords, split alternate side bands in two
// so both adjacent patches still have even perimeters.
fn corners(
    ring: &[u32],
    v: &mut Vec<Point>,
    out: &mut Vec<[u32; 3]>,
    up: bool,
    sides: [usize; 4],
    core: [Point; 4],
) -> Option<()> {
    let n = ring.len();
    let span = n / 4;
    if span < 10 {
        return None;
    }
    let base = v.len() as u32;
    v.extend(core);
    let inner = |i: usize| base + (i % 4) as u32;
    // Split the shorter pair to avoid very thin bands and make the
    // choice independent of the starting vertex and winding.
    let length = |i: usize| {
        let d = sub(core[i], core[(i + 3) % 4]);
        dot(d, d)
    };
    let parity = usize::from(length(0) > length(1));
    let mut mids = [None; 4];
    for (i, &s) in sides.iter().enumerate() {
        let (a, b) = (ring[s], ring[(s + 1) % n]);
        let (c, d) = (inner(i), inner(i + 3));
        if span.is_multiple_of(2) && i % 2 == parity {
            let x = insert(v, a, d, 0.5);
            let y = insert(v, b, c, 0.5);
            quad(out, [a, b, y, x]);
            quad(out, [x, y, c, d]);
            mids[i] = Some((x, y));
        } else {
            quad(out, [a, b, c, d]);
        }
    }
    quad(out, [inner(0), inner(1), inner(2), inner(3)]);
    for (i, &s) in sides.iter().enumerate() {
        let mut arc: Vec<_> = (1..=span).map(|j| ring[(s + j) % n]).collect();
        if let Some((x, _)) = mids[(i + 1) % 4] {
            arc.push(x);
        }
        arc.push(inner(i));
        if let Some((_, y)) = mids[i] {
            arc.push(y);
        }
        patch(&arc, v, out, up, Smooth::Balance)?;
    }
    Some(())
}

// Join opposite sides with rows, then close the two rounded ends
// against the very same row vertices.
fn ends(
    ring: &[u32],
    v: &mut Vec<Point>,
    out: &mut Vec<[u32; 3]>,
    up: bool,
    start: usize,
    arc: usize,
) -> Option<()> {
    let n = ring.len();
    let half = n / 2;
    let at = |i: usize| ring[(start + i) % n];
    // About half as many rows as arc chords, with matching parity.
    let rows = arc - 2 * arc.div_ceil(4);
    let mut previous = Vec::new();
    for j in arc..=half {
        let (a, b) = (at(j), at(n + arc - j));
        let mut column = vec![a];
        column.extend((1..rows).map(|i| insert(v, a, b, i as f64 / rows as f64)));
        column.push(b);
        for (left, right) in previous.windows(2).zip(column.windows(2)) {
            quad(out, [left[0], right[0], right[1], left[1]]);
        }
        if j == arc || j == half {
            let start = if j == arc { 0 } else { half };
            let mut rim: Vec<_> = (start..=start + arc).map(at).collect();
            let seam = &column[1..rows];
            if j == arc {
                rim.extend_from_slice(seam);
            } else {
                rim.extend(seam.iter().rev());
            }
            let offset = rim.len() / 8;
            rim.rotate_left(offset);
            // Weight the shortest edges where the curve meets the seam.
            patch(&rim, v, out, up, Smooth::Uneven)?;
        }
        previous = column;
    }
    Some(())
}
