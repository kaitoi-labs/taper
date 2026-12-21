use super::*;

// Reserve four texels on each side, including at the texture border.
const PAD: usize = 4;
#[derive(Clone)]
struct Rect {
    part: usize,
    island: usize,
    size: Uv,
}

fn fit(rects: &[Rect], side: usize, density: f64) -> Option<Vec<[usize; 2]>> {
    // Left endpoints of horizontal runs, stored in increasing x.
    let mut skyline = vec![(0, 0)];
    let mut origins = Vec::with_capacity(rects.len());
    for r in rects {
        let [w, h] = r
            .size
            .map(|s| (s * density - 1e-7).ceil().max(1.) as usize + 2 * PAD);
        let mut best = side + 1;
        let mut at = 0;
        for (i, &(x, y)) in skyline.iter().enumerate() {
            if x + w > side {
                break;
            }
            if y >= best {
                continue;
            }
            let mut level = y;
            for &(u, v) in &skyline[i + 1..] {
                if u >= x + w || level >= best {
                    break;
                }
                level = level.max(v);
            }
            if level < best {
                best = level;
                at = i
            }
            if best == 0 {
                break;
            }
        }
        if best + h > side {
            return None;
        }
        let x = skyline[at].0;
        let end = skyline.partition_point(|&(u, _)| u < x + w);
        let old = skyline[end - 1].1;
        skyline[at].1 = best + h;
        skyline.drain(at + 1..end);
        if x + w < side && skyline.get(at + 1).is_none_or(|&(u, _)| u != x + w) {
            skyline.insert(at + 1, (x + w, old));
        }
        origins.push([x + PAD, best + PAD]);
    }
    Some(origins)
}

pub(in crate::output) fn pack(
    shapes: &[Charts],
    ids: &[usize],
    side: usize,
    scene: &Scene,
    flip_v: bool,
) -> Result<Vec<Vec<Corners>>> {
    let mut rects = vec![];
    let mut longest = 0_f64;
    for (part, &id) in ids.iter().enumerate() {
        for (island, c) in shapes[id].islands.iter().enumerate() {
            rects.push(Rect {
                part,
                island,
                size: c.size,
            });
            longest = longest.max(c.size[0]).max(c.size[1]);
        }
    }
    // Keep equally sized features in source order. A local edit within a
    // size band should not reshuffle all the other wall strips.
    if rects.len() > (side / (2 * PAD + 1)).pow(2) {
        return Err("Too many UV islands. Increase the atlas size or export a single part.".into());
    }
    let mut answer = None;
    let mut lo = 0;
    // Try tall rows and wide rows without rotating the lettering.
    for wide in [false, true] {
        rects.sort_by_key(|r| {
            let [w, h] = r.size.map(|s| (s / longest * 16.).round() as i32);
            (if wide { [-w, -h] } else { [-h, w] }, r.part, r.island)
        });
        let mut hi = 1025;
        let mut best = None;
        while hi > lo + 1 {
            let mid = (lo + hi) / 2;
            let density = (side - 2 * PAD) as f64 / longest * (mid as f64 / 1024.);
            if let Some(pos) = fit(&rects, side, density) {
                lo = mid;
                best = Some((pos, density));
            } else {
                hi = mid
            }
        }
        if let Some((pos, density)) = best {
            answer = Some((rects.clone(), pos, density))
        }
    }
    let (rects, pos, density) =
        answer.ok_or("UV islands do not fit. Increase the atlas size or export a single part.")?;
    let mut result: Vec<_> = ids
        .iter()
        .map(|&i| vec![[[0_f32; 2]; 4]; shapes[i].faces.len()])
        .collect();
    for (r, origin) in rects.iter().zip(pos) {
        let s = &shapes[ids[r.part]];
        // OBJ reverses the corner order. glTF preserves it and applies
        // the reflection through a group node. Text should read both ways.
        let mirror = scene.parts()[r.part].frame.reflected;
        let sign = if mirror != flip_v { -1. } else { 1. };
        for &i in &s.islands[r.island].faces {
            let uv = s.faces[i].map(|[x, y]| {
                let x = if mirror { r.size[0] - x } else { x };
                let [u, v] = from_fn(|j| ([x, y][j] * density + origin[j] as f64) / side as f64);
                [u as f32, (if flip_v { 1. - v } else { v }) as f32]
            });
            let [a, b, c, d] = uv.map(|t| t.map(f64::from));
            if sign * turn(a, b, c) <= 0.
                || (s.faces[i][3] != s.faces[i][0] && sign * turn(a, c, d) <= 0.)
            {
                return Err(
                    "UV precision lost. Select a smaller assembly or a coarser chord target."
                        .into(),
                );
            }
            result[r.part][i] = uv;
        }
    }
    Ok(result)
}
