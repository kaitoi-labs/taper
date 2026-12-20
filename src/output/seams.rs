//! Hold sharp edges through subdivision. At a crease, each fan of
//! smooth faces gets one nearby vertex. The two new quad strips share
//! the untouched crease, moving poles one edge away from the rim.
use super::*;

fn unit(p: Point) -> Point {
    let len = dot(p, p).sqrt();
    p.map(|v| v / len)
}
struct Corner {
    id: u32,
    next: usize,
    prev: usize,
    twin: usize,
    sharp: bool,
    inset: u32,
}

pub(super) fn refine(m: &mut Mesh, limit: usize) -> Result<Vec<[u32; 4]>> {
    let mut corners = Vec::new();
    let mut edges = BTreeMap::new();
    for f in polygons(m) {
        let start = corners.len();
        let n = arity(f);
        for i in 0..n {
            let id = f[i];
            edges.insert((id, f[(i + 1) % n]), start + i);
            corners.push(Corner {
                id,
                next: start + (i + 1) % n,
                prev: start + (i + n - 1) % n,
                twin: 0,
                sharp: false,
                inset: id,
            });
        }
    }
    let mut degree = vec![0; m.vertices.len()];
    let v = &mut m.vertices;
    let ray = |a: u32, b: u32| sub(v[b as usize], v[a as usize]);
    let normal = |i: usize| {
        let p = &corners[i];
        unit(cross(
            ray(p.id, corners[p.next].id),
            ray(p.id, corners[p.prev].id),
        ))
    };
    let normals: Vec<_> = (0..corners.len()).map(normal).collect();
    for (&(a, b), &i) in &edges {
        let &j = edges
            .get(&(b, a))
            .ok_or("missing opposite edge in seam layout")?;
        corners[i].twin = j;
        // Check the bend at both ends, including on slightly warped quads.
        let sharp = dot(normals[i], normals[corners[j].next])
            .min(dot(normals[j], normals[corners[i].next]))
            < 0.8;
        corners[i].sharp = sharp;
        degree[a as usize] += usize::from(sharp);
    }
    drop(edges);
    let extra: usize = degree.iter().filter(|&&d| d > 1).sum();
    if m.faces.len() + 2 * extra > limit {
        return Err("seam layout exceeds the placed mesh budget".into());
    }

    let mut fan = Vec::new();
    for i in 0..corners.len() {
        let id = corners[i].id;
        if !corners[i].sharp || degree[id as usize] < 2 {
            continue;
        }
        let mut j = i;
        fan.clear();
        loop {
            fan.push(j);
            let k = corners[corners[j].prev].twin;
            if corners[k].sharp {
                break;
            }
            j = k;
        }
        let at = |k: usize| v[corners[k].id as usize];
        let p = at(i);
        let a = sub(at(corners[i].next), p);
        let b = sub(p, at(corners[j].prev));
        let left = cross(normals[i], unit(a));
        let right = cross(normals[j], unit(b));
        let dir = unit(std::array::from_fn(|k| left[k] + right[k]));
        // Near a re-entrant corner a single offset can leave the
        // tangent plane entirely. End the two strips in triangles
        // there instead of introducing another crease between them.
        let aligned = |edge, normal| dot(unit(cross(edge, dir)), normal) > 0.8;
        if !aligned(a, normals[i]) || !aligned(b, normals[j]) {
            continue;
        }
        let mut step = 0.2 * dot(a, a).min(dot(b, b)).sqrt();
        for &k in &fan {
            // Stay inside each incident polygon, with at most 0.25 µm
            // travel normal to its tangent plane (coordinates in mm).
            let n = normals[k];
            step = step.min(0.00025 / dot(dir, n).abs());
            let mut e = corners[k].next;
            while e != corners[k].prev {
                let next = corners[e].next;
                let inward = unit(cross(n, sub(at(next), at(e))));
                let advance = -dot(inward, dir);
                if advance > 1e-12 {
                    step = step.min(0.19 * dot(inward, sub(p, at(e))) / advance)
                }
                e = next;
            }
        }
        if step < 1e-10 || !dir.iter().all(|x| x.is_finite()) {
            return Err("insufficient room for a support vertex".into());
        }
        for &k in &fan {
            corners[k].inset = v.len() as u32
        }
        v.push(std::array::from_fn(|k| p[k] + step * dir[k]));
    }

    let mut out = Vec::new();
    let mut add = |f: [u32; 4], n: Point| -> Result<()> {
        let size = arity(f);
        let p = f.map(|i| v[i as usize]);
        let mut normals = [[0.; 3]; 4];
        for (i, normal) in normals.iter_mut().enumerate().take(size) {
            *normal = cross(sub(p[(i + 1) % size], p[i]), sub(p[(i + 2) % size], p[i]));
        }
        let valid = |i: usize, j: usize| {
            let area = dot(normals[i], n);
            area.is_finite() && area > 0. && dot(normals[i], normals[j]) > 0.
        };
        if (0..size).all(|i| valid(i, 0)) {
            out.push(f);
        } else if size == 4 {
            // Insets can turn a convex cell concave. Emit only an interior
            // diagonal whose two triangles still face the original surface.
            let mut cell = f;
            if !valid(0, 2) || !valid(2, 0) {
                if !valid(1, 3) || !valid(3, 1) {
                    return Err("support strip would fold at this resolution".into());
                }
                cell.rotate_left(1);
            }
            let [a, b, c, d] = cell;
            out.extend([[a, b, c, a], [a, c, d, a]]);
        } else {
            return Err("support strip would fold at this resolution".into());
        }
        Ok(())
    };
    let mut start = 0;
    for (i, c) in corners.iter().enumerate() {
        if c.next == start {
            let mut f = [corners[start].inset; 4];
            for (slot, p) in f.iter_mut().zip(&corners[start..=i]) {
                *slot = p.inset
            }
            add(f, normals[start])?;
            start = i + 1;
        }
        if c.sharp {
            let b = &corners[c.next];
            if c.id != c.inset || b.id != b.inset {
                let end = if b.id == b.inset {
                    [c.inset, c.id]
                } else {
                    [b.inset, c.inset]
                };
                add([c.id, b.id, end[0], end[1]], normals[i])?;
            }
        }
    }
    Ok(out)
}
