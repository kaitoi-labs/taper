//! Subdivide complete quad strips only. A strip stops at a pole, a
//! triangle or a change of direction. Never leave a hanging vertex.
use super::*;

pub(super) fn refine(m: &mut Mesh, limit: usize, paired: bool) -> Result<()> {
    if m.faces.len() > limit {
        return Err("loop layout exceeds the placed mesh budget".into());
    }
    let mut links = BTreeMap::new();
    let length = |i: u32, j: u32| {
        let v = sub(m.vertices[i as usize], m.vertices[j as usize]);
        dot(v, v).sqrt()
    };
    let mut i = 0;
    while i < m.faces.len() {
        let Some(mut q) = cell(m, &m.faces[i..]) else {
            // A native cell can be too twisted for extra edge loops.
            // Skip both halves together so the next strip starts on a cell.
            i += if paired { 2 } else { 1 };
            continue;
        };
        let [a, b, c, d] = q;
        let ratio = (length(a, b) + length(c, d)) / (length(b, c) + length(d, a));
        if ratio < 1. {
            q.rotate_left(1);
        }
        let ratio = ratio.max(1. / ratio);
        if ratio > 1.25 {
            let [a, b, c, d] = q;
            links.insert((a, b), ((d, c), i, ratio));
            links.insert((c, d), ((b, a), i, ratio));
        }
        i += 2
    }
    while let Some((&start, _)) = links.first_key_value() {
        let mut path = vec![];
        let mut edge = start;
        while let Some((to, i, ratio)) = links.remove(&edge) {
            links.remove(&(to.1, to.0));
            path.push((edge, i, ratio));
            edge = to;
            if edge == start {
                break;
            }
        }
        if edge != start || path.len() < 3 {
            continue;
        }
        let ratio = path.iter().map(|p| p.2).sum::<f64>() / path.len() as f64;
        if ratio < 4. {
            continue;
        }
        // Reserve two support loops. Only add more when the complete strip
        // can meet a 20:1 target without exceeding the remaining face budget.
        let mut segments = ((ratio / 3.).ceil() as usize).clamp(3, 12);
        if segments == 12 {
            let longest = path.iter().map(|p| p.2).fold(0., f64::max);
            let spans = (longest / 20.).ceil() as usize;
            if (11..=18).contains(&spans) && m.faces.len() + path.len() * (spans + 1) * 2 <= limit {
                segments = spans + 2;
            }
        }
        if m.faces.len() + path.len() * (segments - 1) * 2 > limit {
            return Err("loop layout exceeds the placed mesh budget".into());
        }
        let mut prev: Vec<_> = path.iter().map(|p| p.0 .0).collect();
        for j in 1..=segments {
            let mut next = Vec::with_capacity(path.len());
            for &((a, b), _, _) in &path {
                if j == segments {
                    next.push(b);
                    continue;
                }
                // Hold both ends of a long cell under subdivision.
                let gap = (0.55 / ratio).min(1. / segments as f64);
                let f = gap + (1. - 2. * gap) * (j - 1) as f64 / (segments - 2) as f64;
                let u = m.vertices[a as usize];
                let v = m.vertices[b as usize];
                next.push(m.vertices.len() as u32);
                m.vertices
                    .push(std::array::from_fn(|k| u[k] + f * (v[k] - u[k])));
            }
            for (k, &(_, idx, _)) in path.iter().enumerate() {
                let l = (k + 1) % path.len();
                let [a, b, c, d] = [prev[k], next[k], next[l], prev[l]];
                let pair = [[a, b, c], [a, c, d]];
                if j == 1 {
                    m.faces[idx..idx + 2].copy_from_slice(&pair)
                } else {
                    m.faces.extend(pair)
                }
            }
            prev = next;
        }
    }
    Ok(())
}
