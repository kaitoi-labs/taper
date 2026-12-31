//! Choose once per distinct turned shape. Link matching straight walls
//! transitively, so a shaft, sleeve and collar retain one circular grid.
use super::*;
use crate::eval::Solid;
type Id = *const Solid;

// A coarse scene chord can erase appreciable volume on a small cut or
// twisted sheet. Try one local correction per distinct under-sampled part.
pub(super) fn detail(s: &Solid, base: &Mesh, q: Resolution) -> Option<Mesh> {
    let sag = q.chord?;
    if base.faces.len() > 256 {
        return None;
    }
    let accurate = |m: &Mesh| (m.volume() / s.volume() - 1.).abs() <= 0.005;
    let next = match s {
        Solid::Revolve(r) => {
            let rim = r.boundary.as_ref()?;
            if accurate(base) {
                return None;
            }
            rim.extrusion(q, false, Sampling::Detail)
        }
        Solid::Sheet(sheet)
            if !sheet.is_fair() && sheet.opening_count() == 0 && !accurate(base) =>
        {
            // Bound the trial even if the sheet is much thinner than the chord.
            let target = (sheet.thickness() * 0.05).max(sag * 0.25);
            if target >= sag {
                return None;
            }
            sheet.mesh(Some(target))
        }
        _ => return None,
    }
    .ok()?;
    if next.faces.len() > 5 * base.faces.len() / 2 || !accurate(&next) {
        return None;
    }
    if next.faces.iter().any(|&tri| thin(&next.vertices, tri)) {
        return None;
    }
    next.validate().ok()?;
    Some(next)
}

// Test the smallest angle using the two longest sides, without
// normalizing either vector or computing inverse trigonometric functions.
pub(super) fn thin(v: &[Point], tri: [u32; 3]) -> bool {
    let (area, sides) = angle_terms(v, tri);
    area <= 10_f64.to_radians().sin().powi(2) * sides
}

// Squared sine of the smallest angle as a ratio, so the thin
// triangle test can compare without division.
pub(super) fn angle_terms(v: &[Point], tri: [u32; 3]) -> (f64, f64) {
    let [a, b, c] = tri.map(|i| v[i as usize]);
    let [u, v, w] = [sub(b, a), sub(c, a), sub(c, b)];
    let [x, y, z] = [u, v, w].map(|e| dot(e, e));
    let n = cross(u, v);
    (dot(n, n), (x * y).max(z * x.max(y)))
}

pub(super) fn grids(scene: &Scene, q: Resolution) -> Result<BTreeMap<Id, usize>> {
    let mut counts = BTreeMap::new();
    let Some(sag) = q.chord.filter(|_| scene.fits().is_empty()) else {
        return Ok(counts);
    };
    let plan = Resolution {
        // Bound the relative loss on small details in a much larger scene.
        // A regular 40-gon loses under 0.42% of its disk area.
        floor: q.floor.max(40),
        adaptive: Some(sag),
        ..q
    };
    let mut walls = BTreeMap::<i64, Vec<_>>::new();
    let mut links = BTreeMap::<Id, Vec<Id>>::new();
    for p in scene.parts() {
        let id = Arc::as_ptr(&p.solid);
        // A potential mating wall has the same radius and overlapping
        // axis segments. Record every placement, even for shared meshes.
        let mut record = |r: f64, lo: f64, hi: f64| {
            if r > 0. {
                let a = placed(p, [0., 0., lo]);
                let b = placed(p, [0., 0., hi]);
                walls
                    .entry((r * 1e6).round() as i64)
                    .or_default()
                    .push((id, a, b));
            }
        };
        let n = match &*p.solid {
            Solid::Cylinder { radius, height } => {
                record(*radius, 0., *height);
                plan.for_radius(*radius).max(plan.floor)
            }
            Solid::Revolve(body) => {
                let grid = match counts.get(&id) {
                    Some(&n) => Some(n),
                    None => body.local_grid(plan, sag)?,
                };
                let Some(n) = grid else {
                    continue;
                };
                for (a, b, c) in body.profile() {
                    if c.is_none() && (a[0] - b[0]).abs() < 1e-9 {
                        record(a[0], a[1], b[1]);
                    }
                }
                n
            }
            _ => continue,
        };
        counts.insert(id, n);
    }
    // Sweep one projection with the greatest spread. False positives
    // only retain extra samples. A shared part can bridge several runs.
    for group in walls.values_mut().filter(|v| v.len() > 1) {
        let axis = (0..3)
            .max_by_key(|&k| {
                let (lo, hi) = group
                    .iter()
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), (_, a, b)| {
                        (lo.min(a[k]).min(b[k]), hi.max(a[k]).max(b[k]))
                    });
                ((hi - lo) * 1e6) as u64
            })
            .unwrap();
        let low = |(_, a, b): &(Id, Point, Point)| a[axis].min(b[axis]);
        group.sort_unstable_by(|a, b| low(a).total_cmp(&low(b)));
        let mut end = f64::NEG_INFINITY;
        let mut owner = group[0].0;
        for wall @ &(id, a, b) in group.iter() {
            if low(wall) > end + 1e-6 {
                owner = id;
            } else if owner != id {
                links.entry(id).or_default().push(owner);
                links.entry(owner).or_default().push(id);
            }
            end = end.max(a[axis].max(b[axis]));
        }
    }
    while let Some(&start) = links.keys().next() {
        let mut pending = vec![start];
        let mut group = vec![];
        let mut n = 0;
        while let Some(id) = pending.pop() {
            if let Some(neighbors) = links.remove(&id) {
                pending.extend(neighbors);
                n = n.max(counts[&id]);
                group.push(id);
            }
        }
        for id in group {
            counts.insert(id, n);
        }
    }
    Ok(counts)
}

/// The height grid of a curved part and its interfaces on that grid.
type Interface = (bool, f64, [f64; 2], [f64; 2]);
fn grid(solid: &Solid) -> Option<(&[Vec<crate::design::Point>], Vec<Interface>)> {
    match solid {
        Solid::Panel(p) if !p.poles().is_empty() => Some((p.poles(), p.interfaces().collect())),
        Solid::Dish(d) => Some((d.poles(), vec![d.interface()])),
        _ => None,
    }
}
/// An insert that rests on a support in every placement.
struct Link {
    slot: usize,
    level: f64,
    count: usize,
    plain: bool,
}

// Two individually acceptable approximations can close a small gap.
// Only compare opposing caps sharing one control net in space. The parts
// may have separate origins on it.
// Multiple placements of one cached shape inherit its tightest budget.
// Print on a curved surface is matched in every layout. The other parts
// need `neighbors`, the assembly layout with a chord target.
pub(super) fn panels(
    scene: &Scene,
    batch: &mut Batch,
    q: Resolution,
    neighbors: bool,
) -> Result<()> {
    // Without a chord target only direct contact counts.
    let sag = q.chord.unwrap_or(0.);
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let mut charts = BTreeMap::<_, (_, _, Vec<_>)>::new();
    let mut uses = vec![0; batch.shapes.len()];
    for (i, p) in scene.parts().iter().enumerate() {
        let Some((poles, interfaces)) = grid(&p.solid) else {
            continue;
        };
        uses[batch.indices[i]] += 1;
        let round = |v: f64| (v * 1e6).round() as i64;
        let [u, v, n] = p.frame.axes;
        let corner = poles[0][0];
        let world = p
            .frame
            .point([p.at[0] + corner[0], p.at[1] + corner[1], 0.]);
        let frame = p.frame.axes.map(|a| a.map(f64::to_bits));
        let origin = [u, v].map(|a| round(dot(world, a)));
        let net: Vec<_> = poles
            .iter()
            .flatten()
            .map(|a| [a[0] - corner[0], a[1] - corner[1], a[2]].map(round))
            .collect();
        // Measure from the first part, so a shared origin adds nothing.
        let base = p.frame.point([0.; 3]);
        let (first, start, rows) = charts
            .entry((frame, origin, net))
            .or_insert_with(|| (base, corner, vec![]));
        let rise = dot(std::array::from_fn(|k| base[k] - first[k]), n);
        let shift = [corner[0] - start[0], corner[1] - start[1]];
        for (up, z, lo, hi) in interfaces {
            let [lo, hi] = [lo, hi].map(|v| [v[0] - shift[0], v[1] - shift[1]]);
            rows.push((z + p.at[2] + rise, up, lo, hi, i, z));
        }
    }
    let mut budget = 4_000_000usize;
    let mut links = BTreeMap::<usize, BTreeMap<usize, Link>>::new();
    let mut degree = vec![0; uses.len()];
    let mut limits = BTreeMap::<usize, (f64, usize)>::new();
    let mut print = vec![];
    for (_, _, rows) in charts.values_mut() {
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Plain inserts drawn on the origin of their support keep their
        // former rule. Lettering, inserts drawn elsewhere and dished tops
        // accept counters and copies.
        let place = |i: usize| {
            let p = &scene.parts()[i];
            (p.frame.point([p.at[0], p.at[1], 0.]), &p.solid)
        };
        let plain = rows.iter().all(|r| {
            let (at, solid) = place(r.4);
            let own = match &**solid {
                Solid::Dish(_) => true,
                Solid::Panel(p) => p.print,
                _ => false,
            };
            at == place(rows[0].4).0 && !own
        });
        if plain && !neighbors {
            continue;
        }
        for &(z, up, lo, hi, a, level) in rows.iter() {
            if !up {
                continue;
            }
            let start = rows.partition_point(|r| r.0 < z - 1e-7);
            for &(h, other, x, y, b, _) in &rows[start..] {
                let gap = h - z;
                if gap > (3. * sag).max(1e-7) {
                    break;
                }
                budget = budget
                    .checked_sub(1)
                    .ok_or("panel contact budget exceeded")?;
                if other || a == b || (0..2).any(|k| hi[k] <= x[k] || lo[k] >= y[k]) {
                    continue;
                }
                let [i, j] = [a, b].map(|k| batch.indices[k]);
                degree[i] += 1;
                degree[j] += 1;
                let simple = matches!(&*scene.parts()[b].solid, Solid::Panel(p) if p.stock.prisms().is_empty());
                if (0..2).all(|k| lo[k] <= x[k] && hi[k] >= y[k])
                    && (!plain || simple && degree[j] == 1 && uses[j] == 1)
                {
                    let link = links.entry(i).or_default().entry(j).or_insert(Link {
                        slot: b,
                        level,
                        count: 0,
                        plain,
                    });
                    link.count += usize::from(link.level == level);
                }
                if gap > 1e-7 && 0.45 * gap < sag {
                    for (id, slot) in [(i, a), (j, b)] {
                        let v = limits.entry(id).or_insert((sag, slot));
                        v.0 = v.0.min(0.45 * gap);
                    }
                }
                if let (false, Solid::Panel(p)) = (plain, &*scene.parts()[b].solid) {
                    print.push(([(i, a), (j, b)], 0.45 * (gap + p.thickness())));
                }
            }
        }
    }
    // Commit a support and all its inserts together. A chained or
    // unsupported contact keeps the tighter independent budgets.
    let mut matched = std::collections::BTreeSet::new();
    'support: for (i, inserts) in links {
        if degree[i] != inserts.values().map(|l| l.count).sum::<usize>() {
            continue;
        }
        let mut pending = Vec::new();
        for (j, link) in inserts {
            if degree[j] != link.count || uses[j] != link.count {
                continue 'support;
            }
            let Solid::Panel(p) = &*scene.parts()[link.slot].solid else {
                continue 'support;
            };
            let part = batch.indices.iter().position(|&k| k == i).unwrap();
            let corner = grid(&scene.parts()[part].solid).unwrap().0[0][0];
            let base = (&batch.shapes[i], link.level, corner);
            let Some(m) = p.conform(&batch.shapes[j], base, link.plain, &mut budget) else {
                continue 'support;
            };
            pending.push((j, m));
        }
        limits.remove(&i);
        matched.insert(i);
        for (j, m) in pending {
            batch.shapes[j] = m;
            limits.remove(&j);
        }
    }
    // Print too detailed to match still has to stay above a curved surface.
    for (pair, room) in print {
        if !matched.contains(&pair[0].0) && (room < sag || q.chord.is_none()) {
            for (id, slot) in pair {
                let v = limits.entry(id).or_insert((room, slot));
                v.0 = v.0.min(room);
            }
        }
    }
    for (id, (s, slot)) in limits {
        batch.shapes[id] = sampled(
            &scene.parts()[slot].solid,
            Resolution {
                adaptive: Some(s),
                ..q
            },
            Sampling::Assembly,
        )?;
    }
    Ok(())
}
