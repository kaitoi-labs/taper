//! Dense through-holes keep every wall sample. Bridge each clockwise rim to
//! a coarser loop in the flat face before passing the remaining area to clip.
use super::*;

// A support loop must stay inside the stock and on its own side of
// every neighboring bore. Only nearby lines can shorten a ray.
fn limits(
    m: &Mesh,
    rim: &[u32],
    circles: &[(V, f64)],
    i: usize,
    reach: f64,
) -> Result<Vec<(V, f64)>> {
    let (c, r) = circles[i];
    let point = |id: u32| xy(m.vertices[id as usize]);
    let mut bounds = Vec::new();
    for (&a, &b) in rim.iter().zip(rim.iter().cycle().skip(1)) {
        let (a, b) = (point(a), point(b));
        let [x, y] = unit(sub(b, a));
        let normal = [y, -x];
        let limit = dot(normal, sub(a, c));
        if limit < reach {
            bounds.push((normal, limit));
        }
    }
    for (j, &(other, radius)) in circles.iter().enumerate() {
        if j != i {
            let d = sub(other, c);
            let limit = r + (norm(d) - radius - r) * 0.5;
            if limit < reach {
                bounds.push((unit(d), limit));
            }
        }
    }
    if bounds.iter().any(|&(_, v)| v <= r + EPS) {
        return Err("leave more clearance between the holes and the sampled rim".into());
    }
    Ok(bounds)
}

pub(super) fn bridge(
    m: &mut Mesh,
    rings: &mut [Vec<u32>],
    outlines: &[Ring],
    up: bool,
) -> Result<()> {
    let (rim, holes) = rings.split_first_mut().unwrap();
    // A smaller existing design can also exceed the budget at fine resolution.
    // Keep the ordinary limit for slots, intersecting tools and polygon cuts.
    if holes.len() > MAX_BORES
        || outlines[1..].iter().any(|wire| {
            wire.iter()
                .any(|e| e.angle == 0. || e.center != wire[0].center)
        })
    {
        return Err("prism cap vertex limit exceeded".into());
    }
    let circles: Vec<_> = outlines[1..]
        .iter()
        .map(|wire| {
            let c = wire[0].center;
            (c, norm(sub(xy(wire[0].a), c)))
        })
        .collect();
    for (i, hole) in holes.iter_mut().enumerate() {
        let (c, r) = circles[i];
        let n = hole.len();
        let point = |id: u32| xy(m.vertices[id as usize]);
        // Anchor the coarse spans on the same ray on both end faces.
        let anchor = (0..n)
            .max_by(|&a, &b| point(hole[a])[0].total_cmp(&point(hole[b])[0]))
            .unwrap();
        hole.rotate_left(anchor);
        let reach = r + 3. * TAU * r / n as f64;
        let bounds = limits(m, rim, &circles, i, reach)?;
        let z = m.vertices[hole[0] as usize][2];
        let start = m.vertices.len();
        let first = m.faces.len();
        let mut count = n.div_ceil(5).clamp(16, 40).next_multiple_of(4);
        while count < n {
            let at = |k: usize| k * n / count;
            let mut outer = Vec::with_capacity(count);
            for k in 0..count {
                let ray = |j| sub(xy(m.vertices[hole[j] as usize]), c);
                let [a, b] = [ray(at(k)), ray(at(k + 1) % n)];
                let [x, y] = unit([a[0] + b[0], a[1] + b[1]]);
                let mut distance = reach;
                for &(normal, limit) in &bounds {
                    let projection = dot(normal, [x, y]);
                    let near = r + 0.9 * (limit - r);
                    if distance * projection > near {
                        distance = near / projection;
                    }
                }
                outer.push(m.vertices.len() as u32);
                m.vertices
                    .push(lift([c[0] + distance * x, c[1] + distance * y], z));
            }
            for k in 0..count {
                for j in at(k)..at(k + 1) {
                    m.faces.push([hole[j], hole[(j + 1) % n], outer[k]]);
                }
                m.faces
                    .push([hole[at(k + 1) % n], outer[(k + 1) % count], outer[k]]);
            }
            // Tight clearances may need shorter spans. Require positive
            // triangles in both millimeters and meters before accepting.
            if m.faces[first..]
                .iter()
                .all(|ids| stable(ids.map(|id| xy(m.vertices[id as usize]))))
            {
                if !up {
                    for tri in &mut m.faces[first..] {
                        tri.swap(1, 2);
                    }
                }
                *hole = outer;
                break;
            }
            m.vertices.truncate(start);
            m.faces.truncate(first);
            count *= 2;
        }
    }
    Ok(())
}
