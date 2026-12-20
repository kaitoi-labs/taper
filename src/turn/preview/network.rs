//! Mesh the radial network in a shared angular grid.
use super::*;

// Sample common patch boundaries at matching parameters. A pole or a
// disappearing arc collapses one side of a quad to a single vertex.
impl radial::Network {
    // Absorb a plain, collinear interval into an adjacent opening.
    // Its intermediate latitude is useful for STEP but adds no curvature.
    fn panels(&self, extend: bool) -> Vec<Panel> {
        use radial::Patch::*;
        let mut panels = self
            .patches
            .iter()
            .map(|&p| Some((p, [None; 2])))
            .collect::<Vec<_>>();
        for (i, p) in self.patches.iter().enumerate() {
            let Skin(b, None) = p else { continue };
            if b.a[1] == b.b[1] || (!extend && b.a[0] != b.b[0]) || b.center.is_some() {
                continue;
            }
            for (neighbor, lower) in [(i + 1, true), (i.wrapping_sub(1), false)] {
                let Some(Some((patch, ends))) = panels.get_mut(neighbor) else {
                    continue;
                };
                let side = usize::from(lower != (b.a[1] < b.b[1]));
                let (seam, far) = if side == 0 { (b.b, b.a) } else { (b.a, b.b) };
                let q = patch.point(self.beta, 0., side as f64);
                if radial::key(q) != radial::key([seam[0], 0., seam[1]]) {
                    continue;
                }
                match patch {
                    Skin(w, Some(_))
                        if (w.a[0] == w.b[0] && b.a[0] == b.b[0])
                            || extend && (w.radius(far[1]) - far[0]).abs() < 1e-8 =>
                    {
                        ends[side] = Some(far[1])
                    }
                    Window(_, c, z) if b.a[0] == b.b[0] && *z == if lower { -1 } else { 1 } => {
                        c.reach = (far[1] - c.tool.z).abs()
                    }
                    _ => continue,
                }
                panels[i] = None;
                break;
            }
        }
        panels.into_iter().flatten().collect()
    }
    pub(in crate::turn) fn mesh(&self, n: usize, radius: f64, mode: Sampling) -> Result<Mesh> {
        use radial::{key, Patch::*};
        let mut m = Mesh::default();
        let mut ids = std::collections::BTreeMap::new();
        let adaptive = mode != Sampling::Grid;
        let legacy = |angle: f64| ((angle * n as f64 / TAU).ceil() as usize).max(4);
        // Scale by the square root for equal chord sag. Keep extra samples
        // at steep intersections and a common lattice on the two sides of a lid.
        // Pair samples at the crown of shallow bores to leave a single tip.
        // A transverse rim stretches the cutter chord by up to sec(theta)
        // on the wall. Crossed drills in solid stock instead meet a sector plane.
        let mut stretch = 1_f64;
        let compact = mode == Sampling::Compact;
        let share = compact || mode == Sampling::Shared;
        let joined = compact && self.pattern.join.is_some() && self.pattern.slot.is_none();
        let shallow_arcs = share
            && self.patches.iter().all(|p| match p {
                Skin(b, Some(t)) if b.a[0] == b.b[0] && b.a[0] >= 2.5 * t.tool.r => {
                    stretch = stretch.max((1. - (t.tool.r / b.a[0]).powi(2)).sqrt().recip());
                    true
                }
                Skin(_, Some(_)) | Window(..) | Barrel { inner: None, .. } => false,
                _ => true,
            });
        let arc = |r: f64, angle: f64| {
            if !adaptive {
                return legacy(angle);
            }
            let rate = (r / radius).sqrt();
            if shallow_arcs && r < radius {
                return ((rate * stretch.sqrt() * angle * n as f64 / TAU).ceil() as usize)
                    .max(if angle == PI { 6 } else { 3 })
                    .next_multiple_of(2);
            }
            if joined {
                return ((rate * 1.05 * angle * n as f64 / TAU - 1e-10).ceil() as usize).max(2);
            }
            let rate = rate.clamp(0.55, 1.);
            ((rate * angle * n as f64 / TAU - 1e-10).ceil() as usize).max(3)
        };
        let boss = self
            .pattern
            .join
            .map_or(0., |b| b.diameter.mm() / 2. + b.blend.mm());
        // Both rims of an offset bore need the denser angular grid.
        let uneven: Vec<_> = self
            .patches
            .iter()
            .filter_map(|p| match *p {
                Lid { span, bore, .. } if span.tool.z != bore.tool.z => Some((span, bore)),
                _ => None,
            })
            .collect();
        // The cubic's wall rail slows at ridges. Reserve the same
        // sampling margin along it and across the section.
        const CUBIC_MARGIN: f64 = 1.25;
        let bridge = self.patches.iter().any(|p| matches!(p, Bridge(_)));
        let rim = |t: radial::Span| {
            let sweep = uneven
                .iter()
                .find(|&&(a, b)| (t.a == a.a && t.b == a.b && t.tool.z == a.tool.z) || t == b)
                .map_or(t.b - t.a, |(a, b)| (a.b - a.a).max(b.b - b.a));
            arc(
                t.tool.r.max(boss),
                if bridge { CUBIC_MARGIN * sweep } else { sweep },
            )
        };
        // The angular grids bound the two circles but a short piece
        // of their spatial intersection can bend much more sharply.
        // Measure it once and share the refinement on all four sheets.
        let mut trims = Vec::new();
        for &patch in &self.patches {
            if let Clipped(q) = patch {
                let count = arc(boss, 2. * (q.bore.b - q.bore.a).max(q.span.b - q.span.a));
                let sag = radius * (1. - (PI / n as f64).cos());
                let grid = if adaptive {
                    trim_grid(count, sag, |v| q.rails(v))?
                } else {
                    (0..=count).map(|j| j as f64 / count as f64).collect()
                };
                trims.push((q, grid));
            }
        }
        // A slot plane intersects a cone in a curve. Both incident faces
        // need identical height stations, including the opposite side.
        let conical = self.conical_slot();
        let panels = if let Some(a) = self.half_span() {
            let mut split = vec![];
            for &p in &self.patches {
                if let Skin(b, None) = p {
                    split.push((Sweep(b, [0., a]), [None; 2]));
                    split.push((Sweep(b, [a, self.beta]), [None; 2]));
                } else {
                    split.push((p, [None; 2]));
                }
            }
            split
        } else if adaptive {
            self.panels(compact)
        } else {
            self.patches.iter().map(|&p| (p, [None; 2])).collect()
        };
        for sector in self.sectors(false) {
            let mut index = |m: &mut Mesh, q| {
                *ids.entry(key(q)).or_insert_with(|| {
                    m.vertices.push(q);
                    m.vertices.len() as u32 - 1
                })
            };
            let panels = self.faces(sector, &panels);
            let mut i = 0;
            while i < panels.len() {
                if share
                    && !bridge
                    && uneven.is_empty()
                    && matches!(panels[i].0, Skin(_, Some(t)) if t.tool.slope==0.)
                {
                    let used = wall(
                        &mut m,
                        &panels[i..],
                        (self.beta, n, compact),
                        sector.reflected,
                        |r, a| arc(r.max(boss), a),
                        |m: &mut Mesh, q| index(m, sector.map(q)),
                    );
                    if m.faces.len() > 1_000_000 {
                        return Err("radial mesh budget exceeded".into());
                    }
                    if used > 0 {
                        i += used;
                        continue;
                    }
                }
                let start = i;
                let (p, mut ends) = panels[i];
                i += 1;
                let Some(p) = sector.local(p, self.beta) else {
                    continue;
                };
                let reverse = sector.reflected != p.reversed();
                let mut trim = None;
                let nv = match p {
                    Side { .. } | Rim(..) if conical => (n / 8).max(4),
                    Slice(q) => ((q.angles[1] - q.angles[0]) * n as f64 / TAU)
                        .ceil()
                        .max(2.) as usize,
                    Tunnel(c, _) | Window(_, c, 0) => arc(c.tool.r, PI),
                    Window(b, c, _) => arc(radius, (c.offset / b.a[0]).asin().abs()),
                    Bridge(s) | Wrap(s) => rim(s.span),
                    Clipped(q) | Channel(q) | Flank(q, _) => {
                        let (_, grid) = trims
                            .iter()
                            .find(|(cut, _)| *cut == q)
                            .ok_or("missing shared cut edge")?;
                        trim = Some(grid);
                        grid.len() - 1
                    }
                    Skin(_, Some(t))
                    | Split(_, _, Some(t))
                    | Blend(t, ..)
                    | Barrel { span: t, .. } => rim(t),
                    Skin(b, None) if b.center.is_some() => arc(radius, HALF),
                    Lid { span: t, .. } => rim(t),
                    _ => 1,
                };
                // Blends use the same strip tessellator as the barrel.
                let steps = |width: f64, scale: f64| -> Result<usize> {
                    let count = ((n as f64 / PI) * (width / radius).sqrt() * scale)
                        .ceil()
                        .max(3.) as usize;
                    if m.faces.len() + 2 * nv * count > crate::mesh::MAX_TRIANGLES {
                        return Err("radial mesh budget exceeded".into());
                    }
                    Ok(count)
                };
                let fixed = match p {
                    Bridge(s) => Some(steps(s.width, CUBIC_MARGIN)?),
                    Clipped(q) => Some(steps(
                        q.width,
                        if q.bridge().is_some() {
                            CUBIC_MARGIN
                        } else {
                            1.
                        },
                    )?),
                    Channel(_) => Some(1),
                    Blend(_, _, d, stop) => Some(steps(d, stop)?),
                    Web(..) | Slice(..) | Side { .. } | Barrel { .. } | Lid { .. } | Tunnel(..) => {
                        Some(1)
                    }
                    _ => None,
                };
                // A seam introduced by the opposite bore or the cap belongs on
                // the trim curve. It need not travel all the way around the wall.
                let mut descending = false;
                if let Skin(b, Some(mut t)) = p {
                    descending = b.a[1] > b.b[1];
                    while let Some(&(Skin(c, Some(q)), tail)) = panels.get(i) {
                        if !joined || b != c || t.tool != q.tool || t.b != q.a {
                            break;
                        }
                        ends[usize::from(!descending)] = tail[usize::from(!descending)];
                        t = q;
                        i += 1;
                    }
                }
                // Keep the sector-local orientation of the first sheet.
                // Only adjacent Skin sheets can extend it.
                let sheet = |k: usize| if k == start { p } else { panels[k].0 };
                let last = sheet(i - 1);
                let (first, last) = if descending { (last, p) } else { (p, last) };
                let mut vertex = |p: radial::Patch, u, v: f64| {
                    if matches!(p, Sweep(..) | Web(..)) {
                        let q = self.placed(sector, p, self.beta, u, v);
                        return (index(&mut m, q), 0.);
                    }
                    let mut local = p.point(self.beta, u, v.clamp(0., 1.));
                    if v < 0. {
                        local[2] = ends[0].unwrap()
                    }
                    if v > 1. {
                        local[2] = ends[1].unwrap()
                    }
                    if !(0. ..=1.).contains(&v) {
                        if let Skin(b, _) = p {
                            if b.a[0] != b.b[0] {
                                let scale = b.radius(local[2]) / local[0].hypot(local[1]);
                                local[0] *= scale;
                                local[1] *= scale;
                            }
                        }
                    }
                    let id = index(&mut m, sector.map(local));
                    (id, local[1].atan2(local[0]))
                };
                let station = |j: usize, count: usize| match trim {
                    // The inside wall traces the shared edge in reverse.
                    Some(grid) if adaptive && matches!(p, Flank(_, true)) => 1. - grid[nv - j],
                    Some(grid) => grid[j],
                    None => j as f64 / count as f64,
                };
                let mut rows = vec![];
                let mut angles = vec![];
                let sparse = (share && conical && matches!(p, Rim(..)))
                    || adaptive
                        && matches!(
                            p,
                            Flank(..)
                                | Wrap(_)
                                | Skin(_, Some(_))
                                | Split(_, _, Some(_))
                                | Window(..)
                        );
                for j in 0..=nv {
                    if sparse && j != 0 && j != nv {
                        continue;
                    }
                    let panel = if j == nv { last } else { first };
                    let v = if j == 0 && ends[0].is_some() {
                        -1.
                    } else if j == nv && ends[1].is_some() {
                        2.
                    } else {
                        station(j, nv)
                    };
                    let edge = if j == 0 {
                        0
                    } else if j == nv {
                        2
                    } else {
                        1
                    };
                    if !adaptive {
                        let steps = if let Some(k) = fixed {
                            k
                        } else if let Sweep(_, [lo, hi]) = p {
                            legacy(hi - lo)
                        } else {
                            legacy(self.beta) * (1 + usize::from(p.split(edge)))
                        };
                        let mut row = (0..=steps)
                            .map(|i| vertex(panel, i as f64 / steps as f64, v).0)
                            .collect::<Vec<_>>();
                        if let Some(t) = p.knot(edge) {
                            row.insert(1, vertex(panel, if j == nv { 1. - t } else { t }, v).0);
                        }
                        rows.push(row);
                        continue;
                    }
                    let split = p
                        .knot(edge)
                        .map(|t| if j == nv { 1. - t } else { t })
                        .or_else(|| p.split(edge).then_some(0.5));
                    let mut row = vec![];
                    let mut arc_angles = vec![];
                    for (lo, hi) in [(0., split.unwrap_or(1.)), (split.unwrap_or(1.), 1.)] {
                        if lo == hi {
                            continue;
                        }
                        let count = if let Some(k) = fixed {
                            k
                        } else {
                            let angle = if let Sweep(_, [start, end]) = p {
                                end - start
                            } else {
                                vertex(panel, hi, v).1 - vertex(panel, lo, v).1
                            };
                            ((angle * n as f64 / TAU - 1e-10).ceil() as usize).max(1)
                        };
                        for i in 0..count {
                            let (id, a) =
                                vertex(panel, lo + (hi - lo) * i as f64 / count as f64, v);
                            row.push(id);
                            if sparse {
                                arc_angles.push(a)
                            }
                        }
                    }
                    let (id, a) = vertex(panel, 1., v);
                    row.push(id);
                    if sparse {
                        arc_angles.push(a);
                        angles.push(arc_angles)
                    }
                    rows.push(row);
                }
                if sparse {
                    let mut edge = vec![];
                    for seq in 0..i - start {
                        let panel = sheet(if descending { i - seq - 1 } else { start + seq });
                        let steps = if let Skin(_, Some(t)) = panel {
                            rim(t)
                        } else {
                            nv
                        };
                        for j in usize::from(seq != 0)..=steps {
                            edge.push(vertex(panel, 0., station(j, steps)));
                        }
                    }
                    if ends[0].is_some() {
                        edge.insert(0, vertex(first, 0., -1.))
                    }
                    if ends[1].is_some() {
                        edge.push(vertex(last, 0., 2.))
                    }
                    if m.faces.len() + rows[0].len() + rows[1].len() + edge.len() > 1_000_000 {
                        return Err("radial mesh budget exceeded".into());
                    }
                    contour(&mut m, &rows, &angles, &edge, reverse);
                    continue;
                }
                if let Border(_, _, knots) = p {
                    if knots[1] > 0. {
                        let mut a = rows[0].remove(0);
                        let b = rows[0][0];
                        let mut chain = vec![];
                        for t in knots {
                            if t > 0. {
                                chain.push(vertex(p, 0., t).0)
                            }
                        }
                        chain.push(rows[1][0]);
                        for id in chain {
                            push(&mut m, [a, b, id], reverse);
                            a = id
                        }
                    }
                }
                for pair in rows.windows(2) {
                    if m.faces.len() + pair[0].len() + pair[1].len() - 2 > 1_000_000 {
                        return Err("radial mesh budget exceeded".into());
                    }
                    stitch(&mut m, &pair[0], &pair[1], reverse);
                }
            }
        }
        Ok(m)
    }
}
// Above a split, two arcs meet one. Walk the shorter diagonal so that
// changing point density never drags an edge through the wall.
fn stitch(m: &mut Mesh, a: &[u32], b: &[u32], reverse: bool) {
    use crate::mesh::{dot, sub};
    let distance = |m: &Mesh, i: u32, j: u32| {
        let d = sub(m.vertices[i as usize], m.vertices[j as usize]);
        dot(d, d)
    };
    let (mut i, mut j) = (0, 0);
    while i + 1 < a.len() || j + 1 < b.len() {
        let (x, y) = (a[i], b[j]);
        let advance_a = if a.len() == b.len() {
            j > i
        } else {
            j + 1 == b.len()
                || i + 1 < a.len() && distance(m, a[i + 1], y) <= distance(m, x, b[j + 1])
        };
        let tri = if advance_a {
            i += 1;
            [x, a[i], y]
        } else {
            j += 1;
            [x, b[j], y]
        };
        push(m, tri, reverse)
    }
}

// A convex opening on an unrolled wall has two angle-monotone halves.
// Join each to its nearest ring, then close the rest of the wall once.
fn contour(
    m: &mut Mesh,
    rows: &[Vec<u32>],
    angles: &[Vec<f64>],
    edge: &[(u32, f64)],
    reverse: bool,
) {
    let peak = (0..edge.len())
        .max_by(|&a, &b| edge[a].1.total_cmp(&edge[b].1))
        .unwrap();
    let mut ends = [0; 2];
    for side in 0..2 {
        let row = &rows[side];
        let theta = &angles[side];
        let mut j = if side == 0 { 0 } else { edge.len() - 1 };
        let mut i = 0;
        while j != peak {
            let next = if side == 0 { j + 1 } else { j - 1 };
            if i + 1 < row.len()
                && (theta[i] <= edge[j].1 + 1e-12
                    || theta[i + 1] - edge[j].1 < edge[next].1 - theta[i])
            {
                push(m, [row[i], row[i + 1], edge[j].0], reverse ^ (side == 1));
                i += 1;
            } else {
                push(m, [row[i], edge[next].0, edge[j].0], reverse ^ (side == 1));
                j = next;
            }
        }
        while i + 1 < row.len() && theta[i] <= edge[j].1 + 1e-10 {
            push(m, [row[i], row[i + 1], edge[j].0], reverse ^ (side == 1));
            i += 1;
        }
        ends[side] = i;
    }
    let [mut i, mut j] = ends;
    let (a, b) = (&rows[0], &rows[1]);
    push(m, [a[i], b[j], edge[peak].0], reverse);
    while i + 1 < a.len() || j + 1 < b.len() {
        if j + 1 == b.len() || i + 1 < a.len() && angles[0][i + 1] <= angles[1][j + 1] {
            push(m, [a[i], a[i + 1], b[j]], reverse);
            i += 1;
        } else {
            push(m, [a[i], b[j + 1], b[j]], reverse);
            j += 1;
        }
    }
}
// In unrolled coordinates a row has two angle-monotone boundaries.
// Stitch the gaps locally, then span the untouched circumference once.
type Panel = (radial::Patch, [Option<f64>; 2]);
fn wall(
    m: &mut Mesh,
    panels: &[Panel],
    (beta, n, compact): (f64, usize, bool),
    reflected: bool,
    steps: impl Fn(f64, f64) -> usize,
    mut vertex: impl FnMut(&mut Mesh, Point) -> u32,
) -> usize {
    use radial::Patch::{Skin, Split};
    let Skin(b, _) = panels[0].0 else { return 0 };
    let r = b.a[0];
    if b.center.is_some() || b.a[1] == b.b[1] || (!compact && r != b.b[0]) {
        return 0;
    }
    let inside = b.a[1] > b.b[1];
    let reverse = inside ^ reflected;
    let mut holes: Vec<(radial::Span, f64, f64, usize, usize)> = vec![];
    let mut widest = 0_f64;
    let mut slot = None;
    for &(patch, ends) in panels {
        let (c, t, y) = match patch {
            Skin(c, Some(t)) => (c, t, None),
            Split(c, y, Some(t)) if compact => (c, t, Some(y)),
            _ => break,
        };
        if c != b || t.tool.r >= r || t.a >= 0. || t.b <= 0. || (holes.is_empty() && t.a != -HALF) {
            break;
        }
        let k = steps(t.tool.r, t.b - t.a);
        let center = -t.a * k as f64 / (t.b - t.a);
        let peak = if r == b.b[0] {
            center.round() as usize
        } else {
            let angle = |j: usize| {
                let [y, z] = t.at(j as f64 / k as f64);
                y / b.radius(z)
            };
            (0..=k)
                .max_by(|&a, &b| angle(a).total_cmp(&angle(b)))
                .unwrap()
        };
        if peak == 0 || peak == k || (center.fract() - 0.5).abs() < 1e-8 {
            break;
        }
        let lo = ends[usize::from(inside)].unwrap_or(t.tool.section(t.a)[1]);
        let hi = ends[usize::from(!inside)].unwrap_or(t.tool.section(t.b)[1]);
        if holes.last().is_some_and(|h| (h.2 - lo).abs() > 1e-8) {
            break;
        }
        holes.push((t, lo, hi, k, peak));
        slot = y;
        if slot.is_some() {
            break;
        }
    }

    if !compact {
        while holes.last().is_some_and(|h| h.0.b != HALF) {
            holes.pop();
        }
    }
    if holes.len() < 2 {
        return 0;
    }
    for &(t, _, _, k, peak) in &holes {
        let [y, z] = t.at(peak as f64 / k as f64);
        widest = widest.max((y / b.radius(z)).asin());
    }
    let count = ((beta * n as f64 / TAU - 1e-10).ceil() as usize).max(1);
    let pitch = beta / count as f64;
    // Put the shared column one sample beyond the widest tip.
    let split = (widest / pitch + 1e-8).floor() as usize + 1;
    if split > count {
        return 0;
    }
    let mut point = |m: &mut Mesh, a: f64, z: f64| {
        let (s, c) = a.sin_cos();
        let r = b.radius(z);
        (vertex(m, [r * c, r * s, z]), a)
    };
    let lower = (0..=count)
        .map(|j| point(m, pitch * j as f64, holes[0].1))
        .collect::<Vec<_>>();
    let &(t, _, h, _, _) = holes.last().unwrap();
    // An opening can finish partway around the last circle. Match
    // both arcs if a slot floor shares that circle.
    let start = if t.b == HALF {
        0.
    } else {
        (t.at(1.)[0] / b.radius(h)).asin()
    };
    let seam = slot.map_or(beta, |y| (y / b.radius(h)).asin());
    let mut upper = vec![];
    for (a, z) in [(start, seam), (seam, beta)] {
        if a >= z {
            continue;
        }
        let len = (((z - a) * n as f64 / TAU - 1e-10).ceil() as usize).max(1);
        upper.extend((0..len).map(|j| point(m, a + ((z - a) / len as f64) * j as f64, h)));
    }
    upper.push(point(
        m,
        if start == 0. {
            pitch * count as f64
        } else {
            beta
        },
        h,
    ));
    let end = if start == 0. {
        split
    } else {
        upper.partition_point(|p| p.1 <= widest + 1e-10)
    };
    if end >= upper.len() {
        return 0;
    }
    let mut last = lower[..=split].to_vec();
    let anchor = lower[split].0;
    for &(t, _, _, k, peak) in &holes {
        let mut arc = (0..=k)
            .map(|j| {
                let [y, z] = t.at(j as f64 / k as f64);
                point(m, (y / b.radius(z)).asin(), z)
            })
            .collect::<Vec<_>>();
        let mut next = arc.split_off(peak);
        arc.push(next[0]);
        next.reverse();
        let edge = arc.last().unwrap().1;
        let extra = ((widest - edge) / pitch - 1e-10).ceil() as usize;
        let z = t.at(peak as f64 / k as f64)[1];
        for j in 1..=extra {
            let v = point(m, edge + (widest - edge) * j as f64 / extra as f64, z);
            arc.push(v);
            next.push(v)
        }
        zipper(m, &last, &arc, reverse);
        push(
            m,
            [last.last().unwrap().0, anchor, arc.last().unwrap().0],
            reverse,
        );
        last = next;
    }
    zipper(m, &last, &upper[..=end], reverse);
    push(m, [last.last().unwrap().0, anchor, upper[end].0], reverse);
    zipper(m, &lower[split..], &upper[end..], reverse);
    holes.len()
}

// The lip slows near a crossing. Compare distance to the chord, not
// parameter speed. Sample either side of center to catch inflections.
fn trim_grid<const N: usize>(
    count: usize,
    sag: f64,
    at: impl Fn(f64) -> [Point; N],
) -> Result<Vec<f64>> {
    use crate::mesh::{dot, sub};
    let seed = count.div_ceil(2).max(2);
    let mut grid = vec![0.];
    let mut a = at(0.);
    let mut pending: Vec<_> = (1..=seed).rev().map(|i| i as f64 / seed as f64).collect();
    while let Some(hi) = pending.pop() {
        let lo = *grid.last().unwrap();
        let b = at(hi);
        let fits = [0.5, 0.25, 0.75].into_iter().all(|t| {
            let sample = at(lo + (hi - lo) * t);
            (0..N).all(|i| {
                let d = sub(b[i], a[i]);
                let q = sub(sample[i], a[i]);
                let u = (dot(q, d) / dot(d, d).max(f64::MIN_POSITIVE)).clamp(0., 1.);
                let gap = sub(q, d.map(|x| x * u));
                dot(gap, gap) <= sag * sag
            })
        });
        if fits {
            grid.push(hi);
            a = b;
        } else {
            let mid = (lo + hi) * 0.5;
            if grid.len() + pending.len() >= 8 * count || mid == lo || mid == hi {
                return Err("cut edge exceeds mesh sampling budget".into());
            }
            pending.extend([hi, mid]);
        }
    }
    Ok(grid)
}
