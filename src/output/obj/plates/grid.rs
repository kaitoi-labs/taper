//! Fill a regularly perforated rectangle with shared quad strips. Require
//! complete, centered through-bores and the original angular samples.
use super::*;
use crate::turn::Footprint;

pub(super) fn fill(old: &Mesh, body: &Boundary, room: usize) -> Option<Mesh> {
    let holes = body.tools.len();
    if holes < 2 {
        return None;
    }
    let caps: Vec<_> = body.faces.iter().filter(|f| f.cap.is_some()).collect();
    if caps.len() != 2
        || caps.iter().any(|f| {
            f.rings.len() != holes + 1
                || f.rings[0].len() != 4
                || f.rings[0].iter().any(|e| e.angle != 0.)
        })
    {
        return None;
    }
    let [mut lo, mut hi] = [old.vertices[0]; 2];
    for p in &old.vertices {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    let mut circles = Vec::with_capacity(holes);
    for tool in body.tools.values() {
        let Footprint::Disk { center, diameter } = tool.outline else {
            return None;
        };
        if tool.add || tool.heights[0].mm() > lo[2] || tool.heights[1].mm() < hi[2] {
            return None;
        }
        circles.push((center.map(|v| v.mm()), diameter.mm() * 0.5));
    }
    circles.sort_by(|a, b| a.0[1].total_cmp(&b.0[1]).then(a.0[0].total_cmp(&b.0[0])));
    let nx = circles
        .iter()
        .take_while(|q| q.0[1] == circles[0].0[1])
        .count();
    let ny = holes / nx;
    // Four equal runs make a loop. The only other input sites are
    // the four stock corners on each face.
    let k = old.vertices.len().checked_sub(8)? / (8 * holes);
    if nx * ny != holes || !(2..=8).contains(&k) || old.vertices.len() != 8 + 8 * k * holes {
        return None;
    }
    let dx = (hi[0] - lo[0]) / nx as f64;
    let dy = (hi[1] - lo[1]) / ny as f64;
    let mut m = Mesh {
        vertices: old.vertices.clone(),
        faces: Vec::with_capacity(old.faces.len()),
    };
    let mut ids: HashMap<_, _> = old
        .vertices
        .iter()
        .enumerate()
        .map(|(i, &p)| (key(p), i as u32))
        .collect();
    // A four-sided outline can also be a trapezoid. Require the stock
    // corners themselves before introducing any intermediate edge points.
    for x in [lo[0], hi[0]] {
        for y in [lo[1], hi[1]] {
            for z in [lo[2], hi[2]] {
                ids.get(&key([x, y, z]))?;
            }
        }
    }
    let mut quad = |[a, b, c, d]: [u32; 4]| {
        m.faces.extend([[a, b, c], [a, c, d]]);
    };
    let mut ring = Vec::with_capacity(4 * k);
    for (index, ([x, y], radius)) in circles.into_iter().enumerate() {
        let (col, row) = (index % nx, index / nx);
        let center = [
            lo[0] + (col as f64 + 0.5) * dx,
            lo[1] + (row as f64 + 0.5) * dy,
            0.,
        ];
        if key(center) != key([x, y, 0.]) || 2. * radius >= dx.min(dy) {
            return None;
        }
        ring.clear();
        for j in 0..4 * k {
            let angle = std::f64::consts::TAU * (j as f64 - (k / 2) as f64) / (4 * k) as f64;
            let (s, c) = angle.sin_cos();
            let r = j % k;
            let (a, b) = match j / k {
                0 => (k, r),
                1 => (k - r, k),
                2 => (0, k - r),
                _ => (r, 0),
            };
            let mut inner = [0; 2];
            let mut outer = [0; 2];
            for (side, z) in [lo[2], hi[2]].into_iter().enumerate() {
                inner[side] = *ids.get(&key([x + c * radius, y + s * radius, z]))?;
                let pt = [
                    lo[0] + dx * (col * k + a) as f64 / k as f64,
                    lo[1] + dy * (row * k + b) as f64 / k as f64,
                    z,
                ];
                outer[side] = *ids.entry(key(pt)).or_insert_with(|| {
                    m.vertices.push(pt);
                    (m.vertices.len() - 1) as u32
                });
            }
            ring.push((inner, outer));
        }
        for j in 0..4 * k {
            let ([a, b], [p, q]) = ring[j];
            let ([c, d], [r, s]) = ring[(j + 1) % (4 * k)];
            quad([q, s, d, b]);
            quad([p, a, c, r]);
            quad([c, a, b, d]);
            if [col + 1 == nx, row + 1 == ny, col == 0, row == 0][j / k] {
                quad([p, r, s, q]);
            }
        }
    }
    if m.faces.len() > old.faces.len() + room
        || !m
            .faces
            .as_chunks::<2>()
            .0
            .iter()
            .all(|pair| cell(&m, pair).is_some_and(|q| !sharp(&m, q)))
    {
        return None;
    }
    m.validate().ok()?;
    Some(m)
}
