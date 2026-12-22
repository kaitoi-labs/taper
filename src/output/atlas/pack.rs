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

// The conservative vertical span of each strip of the island. Include
// a margin on all sides before comparing against the filled columns.
// An extremum in a strip is either a vertex or an edge crossing.
fn profile(s: &Charts, r: &Rect, mirrored: bool, scale: f64, step: usize, swap: bool) -> Vec<Uv> {
    let margin = PAD as f64;
    let step = step as f64;
    let span = (r.size[usize::from(swap)] * scale + 2. * margin) / step;
    let mut result = vec![[f64::INFINITY, 0.]; span.ceil() as usize];
    let transform = |[x, y]: Uv| {
        let x = if mirrored { r.size[0] - x } else { x };
        if swap {
            [r.size[1] - y, x]
        } else {
            [x, y]
        }
    };
    for &f in &s.islands[r.island].faces {
        let p = s.faces[f].map(transform);
        for i in 0..4 {
            let [mut a, mut b] = [p[i], p[(i + 1) % 4]];
            if a[0] > b[0] {
                std::mem::swap(&mut a, &mut b)
            }
            let x = a[0] * scale;
            let end = b[0] * scale;
            let left = (x / step) as usize;
            let right = (((end + 2. * margin) / step).ceil() as usize).min(result.len());
            let slope = if end > x {
                (b[1] - a[1]) * scale / (end - x)
            } else {
                0.
            };
            for (j, h) in result[left..right].iter_mut().enumerate() {
                let u = (left + j) as f64 * step;
                let p = a[1] * scale + (u - 2. * margin - x).max(0.) * slope;
                let q = b[1] * scale - (end - u - step).max(0.) * slope;
                h[0] = h[0].min(p.min(q));
                h[1] = h[1].max(p.max(q) + 2. * margin)
            }
        }
    }
    result
}

fn outlines(
    rects: &[Rect],
    side: usize,
    density: f64,
    shapes: &[&Charts],
    ids: &[usize],
    scene: &Scene,
) -> Option<Vec<Placement>> {
    // Limit the scan to 256 columns. Heights retain texel precision.
    let step = (side / 256).max(1);
    // At every row remember the top of the closest occupied span below it.
    // A collision skips that entire span, leaving cavities usable.
    let mut sky = vec![vec![0u16; side]; side / step];
    // Columns only fill up. A span that could not fit below a row will
    // never fit there later. Cap the lookup at 64 texels (about 33 KiB).
    let mut floors = vec![[0u16; 65]; sky.len()];
    let mut placements = Vec::with_capacity(rects.len());
    for r in rects {
        let mut best = side + 1;
        let mut pos = None;
        for swap in [false, true] {
            let height = r.size[usize::from(!swap)] * density + 2. * PAD as f64;
            if height.ceil() as usize >= best {
                continue;
            }
            let mut bars = profile(
                shapes[ids[r.part]],
                r,
                scene.parts()[r.part].frame.reflected,
                density,
                step,
                swap,
            );
            let width = bars.len() * step;
            if width > side {
                continue;
            }
            for reverse in [false, true] {
                if reverse {
                    if bars.iter().all(|b| b[0] < 1. && b[1] > height - 1.) {
                        break;
                    }
                    bars.reverse();
                    for b in &mut bars {
                        *b = [height - b[1], height - b[0]];
                    }
                }
                let steps: Vec<_> = bars
                    .iter()
                    .map(|b| {
                        [
                            b[0].max(0.).floor() as usize,
                            b[1].ceil().min(height.ceil()) as usize,
                        ]
                    })
                    .collect();
                if steps.iter().any(|b| b[1] <= b[0]) {
                    continue;
                }
                let (anchor, &[bottom, top]) =
                    steps.iter().enumerate().max_by_key(|(_, b)| b[1] - b[0])?;
                let h = (top - bottom).min(64);
                let mut y = best - height.ceil() as usize;
                let mut at = None;
                for (i, cols) in sky.windows(steps.len()).enumerate() {
                    // The tallest bar gives a lower bound. Check the full
                    // outline as before, including cavities and taller spans.
                    let floor = &mut floors[i + anchor][h];
                    let mut next = *floor as usize;
                    while next < y + bottom {
                        let end = cols[anchor][next + h - 1] as usize;
                        if end <= next {
                            break;
                        }
                        next = end;
                    }
                    *floor = next as u16;
                    let mut row = next.saturating_sub(bottom);
                    while row < y {
                        let mut lift = row;
                        for (col, &[a, b]) in cols.iter().zip(&steps) {
                            lift = lift.max((col[row + b - 1] as usize).saturating_sub(a));
                            if lift >= y {
                                break;
                            }
                        }
                        if lift == row {
                            y = row;
                            at = Some(i);
                            break;
                        }
                        row = lift;
                    }
                    if y == 0 {
                        break;
                    }
                }
                if let Some(x) = at {
                    best = y + height.ceil() as usize;
                    let mut origin = [(x * step + PAD) as f64, (y + PAD) as f64];
                    if reverse {
                        origin[0] +=
                            width as f64 - 2. * PAD as f64 - r.size[usize::from(swap)] * density;
                    }
                    pos = Some((x, y, steps, (origin, swap as u8 + 2 * reverse as u8)));
                }
            }
        }
        let (x, y, bars, placement) = pos?;

        for (col, [a, b]) in sky[x..].iter_mut().zip(bars) {
            let start = y + a;
            let end = y + b;
            // A gap shorter than both margins cannot hold a new island.
            // Coalesce those gaps while keeping the column monotone.
            let top = (col[(end + 2 * PAD - 1).min(side - 1)] as usize).max(end);
            let left = col[..start].partition_point(|&v| (v as usize) + 2 * PAD <= start);
            let right = col.partition_point(|&v| (v as usize) <= top);
            col[left..right].fill(top as u16);
        }
        placements.push(placement);
    }
    Some(placements)
}

type Placement = (Uv, u8);
struct Layout {
    density: f64,
    area: f64,
    uv: Vec<Vec<Corners>>,
}

pub(super) fn pack(
    shapes: &[Charts],
    trials: &[Option<Charts>],
    ids: &[usize],
    side: usize,
    scene: &Scene,
    flip_v: bool,
) -> Result<Vec<Vec<Corners>>> {
    let current: Vec<_> = shapes.iter().collect();
    let mut candidate = place(&current, ids, side, scene, flip_v, true);
    // Compare the actual occupied area. A tidier unwrap can be longer
    // and force the entire assembly to use fewer texels per millimetre.
    if candidate.is_err() || shapes.iter().any(|s| s.original.is_some()) {
        let prior: Vec<_> = shapes
            .iter()
            .map(|s| s.original.as_deref().unwrap_or(s))
            .collect();
        if let Ok(base) = place(&prior, ids, side, scene, flip_v, false) {
            if !matches!(&candidate,Ok(c) if c.area>=base.area && c.density>=base.density) {
                candidate = Ok(base);
            }
        }
    }
    // Keep thread improvements independent of a possible extra rim
    // seam. Only cut if that rim sets the scale of the whole texture.
    if trials.iter().all(Option::is_none) {
        return candidate.map(|c| c.uv);
    }
    let mut selected = current;
    for split in [false, true] {
        let mut trial = selected.clone();
        let mut changed = false;
        for (i, alt) in trials.iter().enumerate() {
            let Some(t) = alt else { continue };
            if split != (t.islands.len() > shapes[i].islands.len()) {
                continue;
            }
            if split
                && candidate.as_ref().is_ok_and(|c| {
                    !shapes[i].islands.iter().any(|s| {
                        s.size[0].max(s.size[1]) * c.density >= (side - 2 * PAD) as f64 - 0.01
                    })
                })
            {
                continue;
            }
            trial[i] = t;
            changed = true;
        }
        if !changed {
            continue;
        }
        let Ok(layout) = place(&trial, ids, side, scene, flip_v, true) else {
            continue;
        };
        let gain = if split { 1.1 } else { 1. };
        if candidate
            .as_ref()
            .is_ok_and(|b| layout.density < gain * b.density || layout.area < b.area)
        {
            continue;
        }
        selected = trial;
        candidate = Ok(layout);
    }
    candidate.map(|c| c.uv)
}

fn place(
    shapes: &[&Charts],
    ids: &[usize],
    side: usize,
    scene: &Scene,
    flip_v: bool,
    outline: bool,
) -> Result<Layout> {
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
            answer = Some((
                rects.clone(),
                pos.into_iter()
                    .map(|o| (o.map(|v| v as f64), 0))
                    .collect::<Vec<_>>(),
                density,
            ))
        }
    }
    // Retain the rectangular solution as a floor. Skip nesting when
    // already width limited or when dense instances would dominate cost.
    if outline && lo < 1024 && rects.len() <= 12000 {
        rects.sort_by(|a, b| {
            b.size[0]
                .max(b.size[1])
                .total_cmp(&a.size[0].max(a.size[1]))
        });
        let mut hi = 1025;
        while hi > lo + (lo / 64).max(3) {
            let mid = (lo + hi) / 2;
            let density = (side - 2 * PAD) as f64 / longest * (mid as f64 / 1024.);
            if let Some(pos) = outlines(&rects, side, density, shapes, ids, scene) {
                lo = mid;
                answer = Some((rects.clone(), pos, density));
            } else {
                hi = mid
            }
        }
    }
    let (rects, pos, density) =
        answer.ok_or("UV islands do not fit. Increase the atlas size or export a single part.")?;
    let mut result: Vec<_> = ids
        .iter()
        .map(|&i| vec![[[0_f32; 2]; 4]; shapes[i].faces.len()])
        .collect();
    let mut area = 0.;
    for (r, (origin, rot)) in rects.iter().zip(pos) {
        let s = shapes[ids[r.part]];
        // OBJ reverses the corner order. glTF preserves it and applies
        // the reflection through a group node. Text should read both ways.
        let mirror = scene.parts()[r.part].frame.reflected;
        let sign = if mirror != flip_v { -1. } else { 1. };
        for &i in &s.islands[r.island].faces {
            let uv = s.faces[i].map(|[x, y]| {
                let x = if mirror { r.size[0] - x } else { x };
                let [w, h] = r.size;
                let [x, y] = match rot {
                    1 => [h - y, x],
                    2 => [w - x, h - y],
                    3 => [y, w - x],
                    _ => [x, y],
                };
                let [u, v] = from_fn(|j| ([x, y][j] * density + origin[j]) / side as f64);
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
            area += sign * (turn(a, b, c) + turn(a, c, d));
            result[r.part][i] = uv;
        }
    }
    Ok(Layout {
        density,
        area,
        uv: result,
    })
}
