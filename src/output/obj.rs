//! Recover safe quad cells and write indexed OBJ faces.
use super::*;
use crate::mesh::{QUAD_COSINE, QUAD_WARP};
use std::collections::HashMap;

// Mesh strips emit the two halves of a cell consecutively. Recover a
// four-sided face only if both diagonals are safe. Preserve the original
// diagonal as corners 0 and 2, including under a reflected placement.
pub(super) fn cell(mesh: &Mesh, pair: &[[u32; 3]]) -> Option<[u32; 4]> {
    join(mesh, pair, false, QUAD_WARP)
}
fn join(mesh: &Mesh, pair: &[[u32; 3]], panel: bool, warp: f64) -> Option<[u32; 4]> {
    let mut abc = pair[0];
    let next = *pair.get(1)?;
    for _ in 0..3 {
        let [a, b, c] = abc;
        if let Some(i) = next.iter().position(|&v| v == a) {
            let d = next[(i + 2) % 3];
            if next[(i + 1) % 3] == c && b != d {
                let quad = [a, b, c, d];
                let p = quad.map(|j| mesh.vertices[j as usize]);
                let e = std::array::from_fn::<_, 4, _>(|j| sub(p[(j + 1) % 4], p[j]));
                // The panel sampler pairs only certified rectangular cells.
                if panel
                    && (0..2).any(|k| {
                        (0..4).all(|i| e[i][(i + k) % 2] == 0. && e[i][(i + k + 1) % 2] != 0.)
                    })
                {
                    return Some(quad);
                }
                let normal = cross(e[0], e[1]);
                let area = dot(normal, normal).sqrt();
                // A conservative 2 micrometre warp cap for readers that
                // triangulate the other way. Reject folds and acute corners.
                if area == 0. || dot(normal, sub(p[3], p[0])).abs() > warp * area {
                    return None;
                }
                for j in 0..4 {
                    let (u, v) = (e[j], e[(j + 1) % 4]);
                    let n = cross(u, v);
                    if dot(n, normal) <= QUAD_COSINE * area * dot(n, n).sqrt()
                        || dot(u, v).powi(2) > 0.93 * dot(u, u) * dot(v, v)
                    {
                        return None;
                    }
                }
                return Some(quad);
            }
        }
        abc.rotate_left(1);
    }
    None
}
// The repeated first index marks a triangle internally and is never written.
pub(super) fn arity([a, _, _, d]: [u32; 4]) -> usize {
    if a == d {
        3
    } else {
        4
    }
}
pub(super) fn polygons(m: &Mesh) -> impl Iterator<Item = [u32; 4]> + '_ {
    faces(m, false)
}
fn faces(m: &Mesh, panel: bool) -> impl Iterator<Item = [u32; 4]> + '_ {
    let mut remaining = m.faces.as_slice();
    std::iter::from_fn(move || {
        let &[a, b, c] = remaining.first()?;
        let face = join(m, remaining, panel, QUAD_WARP).unwrap_or([a, b, c, a]);
        remaining = &remaining[arity(face) - 2..];
        Some(face)
    })
}
// A trim transition emits one triangle on each skin per step. Stay
// within a single fan and remove a spoke only if both sides can join.
// Neighboring cells and the actual render triangles remain untouched.
fn sheet(mesh: &Mesh, sag: f64, mut emit: impl FnMut([u32; 4])) {
    type Pair = [[u32; 3]; 2];
    let merge = |p: &Pair, q: &Pair| {
        let skin = |i: usize| join(mesh, &[p[i], q[i]], false, sag.min(QUAD_WARP));
        Some([skin(0)?, skin(1)?])
    };
    let pairs = mesh.faces.as_chunks::<2>().0;
    for fan in pairs.chunk_by(|p, q| p[0][0] != p[1][0] && p[0][0] == q[0][0] && p[1][0] == q[1][0])
    {
        let [a, b, c] = fan[0][0];
        if fan[0][1][..2] == [a, c] {
            // The sheet sampler certifies both splits on regular cells.
            emit([a, b, c, fan[0][1][2]]);
            continue;
        }
        // The plane test starts on the first triangle. In a crowded
        // fan try the other plane only for two otherwise unused triangles.
        let n = fan.len();
        let fit = |i: usize| {
            let j = (i + 1) % n;
            merge(&fan[i], &fan[j]).or_else(|| {
                if n < 8
                    || merge(&fan[(i + n - 1) % n], &fan[i]).is_some()
                    || merge(&fan[j], &fan[(j + 1) % n]).is_some()
                {
                    return None;
                }
                merge(&fan[j], &fan[i])
            })
        };
        let mut rest = 0..n;
        if n > 2 {
            if let Some(cells) = fit(n - 1) {
                cells.into_iter().for_each(&mut emit);
                rest = 1..n - 1;
            }
        }
        while let Some(i) = rest.next() {
            if !rest.is_empty() {
                if let Some(cells) = fit(i) {
                    cells.into_iter().for_each(&mut emit);
                    rest.next();
                    continue;
                }
            }
            for [u, v, w] in fan[i] {
                emit([u, v, w, u]);
            }
        }
    }
}
// Keep the structured grid first. Near cuts and curved outlines try
// remaining neighbors in order of their worst corner quality. The
// shared diagonal stays at indices 0 and 2 for an exact round trip.
fn borders(mesh: &Mesh, fits: impl Fn([Point; 4]) -> bool, mut emit: impl FnMut([u32; 4])) {
    let mut tris = Vec::new();
    for q in faces(mesh, true) {
        if arity(q) == 4 {
            emit(q)
        } else {
            tris.push(q)
        }
    }
    let mut edges = std::collections::HashMap::new();
    let mut options = vec![];
    for (i, &[x, y, z, _]) in tris.iter().enumerate() {
        for [a, b, c] in [[x, y, z], [y, z, x], [z, x, y]] {
            let Some((j, d)) = edges.remove(&(a, c)) else {
                edges.insert((c, a), (i, b));
                continue;
            };
            let q = [a, b, c, d];
            let p = q.map(|k| mesh.vertices[k as usize]);
            let e = std::array::from_fn::<_, 4, _>(|k| sub(p[(k + 1) % 4], p[k]));
            let score = (0..4).map(|k| {
                let (u, v) = (e[k], e[(k + 1) % 4]);
                2. * cross(u, v)[2] / (dot(u, u) + dot(v, v))
            });
            let quality = score
                .clone()
                .fold(1., f64::min)
                .max(-score.fold(-1., f64::max));
            if quality >= 0.45 && fits(p) {
                options.push((quality, i, j, q))
            }
        }
    }
    options.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let mut used = vec![false; tris.len()];
    for (_, i, j, q) in options {
        if !used[i] && !used[j] {
            used[i] = true;
            used[j] = true;
            emit(q)
        }
    }
    for (t, taken) in tris.into_iter().zip(used) {
        if !taken {
            emit(t)
        }
    }
}

pub(super) fn obj(
    scene: &Scene,
    batch: &Batch,
    strips: Option<&[ObjFaces]>,
    sag: Option<f64>,
    size: Option<usize>,
) -> Result<Vec<u8>> {
    use std::fmt::Write;
    let visit = |index: usize, part: &Instance, mut emit: &mut dyn FnMut([u32; 4])| {
        let m = &batch.shapes[index];
        if let Some(faces) = strips {
            faces[index].iter().copied().for_each(&mut emit)
        } else {
            match (sag, part.solid.as_ref()) {
                (Some(t), crate::eval::Solid::Sheet(_)) => sheet(m, t, emit),
                (Some(t), crate::eval::Solid::Panel(p)) if p.bowl().is_none() => {
                    borders(m, p.cell_check(t), emit)
                }
                _ => polygons(m).for_each(emit),
            }
        }
    };
    let atlas = if let Some(side) = size {
        let mut charts: Vec<_> = (0..batch.shapes.len()).map(|_| None).collect();
        let mut cells = vec![];
        for (part, &id) in scene.parts().iter().zip(&batch.indices) {
            if charts[id].is_none() {
                cells.clear();
                visit(id, part, &mut |q| cells.push(q));
                charts[id] = Some(atlas::Charts::new(&batch.shapes[id], &cells)?);
            }
        }
        let shapes = charts
            .into_iter()
            .collect::<Option<Vec<_>>>()
            .ok_or("missing mesh for UV atlas")?;
        Some(atlas::pack(&shapes, &batch.indices, side, scene, false)?)
    } else {
        None
    };
    let mut next = 1;

    let mut out = String::from("# Units mm, Z up\n");
    writeln!(out, "# {}", Producer::default().credit()).unwrap();
    let mut start = 1;
    for (i, (part, &index)) in scene.parts().iter().zip(&batch.indices).enumerate() {
        let m = &batch.shapes[index];
        writeln!(out, "o {}", part.path).unwrap();
        for &v in &m.vertices {
            let [x, y, z] = placed(part, v);
            writeln!(out, "v {x} {y} {z}").unwrap();
        }

        let mut ids = HashMap::new();
        let mut face = 0;
        visit(index, part, &mut |points| {
            let n = arity(points);
            let mut indices = [0; 4];
            if let Some(uv) = &atlas {
                for (j, [u, v]) in uv[i][face][..n].iter().copied().enumerate() {
                    indices[j] = *ids.entry((u.to_bits(), v.to_bits())).or_insert_with(|| {
                        writeln!(out, "vt {u} {v}").unwrap();
                        next += 1;
                        next - 1
                    });
                }
            }
            face += 1;
            out.push('f');
            for j in 0..n {
                let k = if part.frame.reflected && j > 0 {
                    n - j
                } else {
                    j
                };
                write!(out, " {}", start + points[k]).unwrap();
                if atlas.is_some() {
                    write!(out, "/{}", indices[k]).unwrap()
                }
            }
            out.push('\n')
        });
        start += m.vertices.len() as u32;
    }
    Ok(out.into_bytes())
}
