//! Share vertex indices between a turned body and its attachments.
mod enclosure;
mod formed;
mod mount;
mod network;
mod rounds;
use super::*;
use crate::design::Point;
use crate::mesh::{Mesh, Sampling};
use std::f64::consts::{FRAC_PI_2 as HALF, TAU};

fn quad(m: &mut Mesh, [a, b, c, d]: [u32; 4]) {
    if a != b {
        m.faces.push([a, b, c])
    }
    if c != d {
        m.faces.push([a, c, d])
    }
}
fn strip(m: &mut Mesh, a: &[u32], b: &[u32]) {
    for i in 0..a.len() {
        let j = (i + 1) % a.len();
        quad(m, [a[i], a[j], b[j], b[i]])
    }
}
fn ring(m: &mut Mesh, [r, z]: Rz, angles: &[f64]) -> Vec<u32> {
    let start = m.vertices.len() as u32;
    if r == 0. {
        m.vertices.push([0., 0., z]);
        return vec![start; angles.len()];
    }
    m.vertices
        .extend(angles.iter().map(|a| [r * a.cos(), r * a.sin(), z]));
    (start..m.vertices.len() as u32).collect()
}
impl Band {
    // At any azimuth the polygonal ring moves its profile chord inwards.
    // On a bore round this moves away from the fillet center, opposing
    // the profile error. The larger individual sag bounds the deviation.
    // On an outside round the errors add, using this band's outer radius.
    fn budget(&self, sag: f64, loss: f64) -> f64 {
        let r = self.a[0].max(self.b[0]);
        if self.center.is_some_and(|c| r <= c[0]) {
            sag
        } else {
            sag - r * loss
        }
    }
    fn samples(&self, allowance: Option<f64>, limit: usize) -> usize {
        let Some(c) = self.center else { return 1 };
        let Some(sag) = allowance.filter(|&x| x > 0.) else {
            return limit;
        };
        let [x, y] = sub(self.a, c);
        let angle = (1. - (sag / x.hypot(y)).min(1.)).acos();
        ((HALF / (2. * angle)).ceil() as usize).clamp(3, limit)
    }
}
impl Body {
    // A quarter circle sampled with k chords loses at most
    // r² (π/2)³ / (12 k²) of section area. Revolve each loss at
    // its largest radius and reserve the rest for angular sampling.
    fn round_weight(&self) -> f64 {
        let weight: f64 = self
            .bands
            .iter()
            .filter_map(|b| {
                let [x, y] = sub(b.a, b.center?);
                Some((x * x + y * y) * b.a[0].max(b.b[0]))
            })
            .sum();
        TAU * HALF.powi(3) * weight / (12. * self.volume)
    }
    // Reserve enough of the chord for profile rounds. Search the legal
    // grids for the fewest quads before linking equal-radius cylinders.
    pub(crate) fn local_grid(&self, q: crate::mesh::Resolution, sag: f64) -> Result<Option<usize>> {
        if self.boundary.is_some()
            || self.joint.is_some()
            || self.pad.is_some()
            || self
                .radial
                .as_ref()
                .is_some_and(|net| net.pattern.join.is_none() || net.pattern.slot.is_some())
        {
            return Ok(None);
        }
        let start = q.for_radius(self.radius).max(q.floor);
        if self.bands.iter().all(|b| b.center.is_none()) {
            return Ok(Some(start));
        }
        let weight = self.round_weight();
        // An outer roll can approach the size of the stock. At most
        // one meridian sample per circumferential interval. The
        // 65th step is the sentinel for an exhausted chord budget.
        let split = if self.untrimmed() { 4 } else { 8 };
        let mut best = None;
        for n in (start..=512).step_by(4) {
            if best.is_some_and(|(cost, _)| cost <= n * self.bands.len()) {
                break;
            }
            let steps = self.assembly_steps(weight, n, sag);
            let mut count = 0;
            for b in &self.bands {
                let k = steps(b).steps;
                if k > (n / split).clamp(3, 64) {
                    count = 0;
                    break;
                }
                count += k;
            }
            if count > 0 && best.is_none_or(|(cost, _)| n * count < cost) {
                best = Some((n * count, n));
            }
        }
        best.map(|(_, n)| Some(n))
            .ok_or_else(|| "assembly chord requires more than 512 segments".into())
    }

    pub(crate) fn sample(
        &self,
        quality: crate::mesh::Resolution,
        mode: Sampling,
        spokes: &[f64],
    ) -> Result<Mesh> {
        if let Some(p) = &self.pull {
            return p.mesh(self, quality);
        }
        if let Some(b) = &self.boundary {
            return b.mesh(quality);
        }
        let n = quality.radial;
        if let Some(net) = &self.radial {
            return net.mesh(
                n,
                self.radius,
                if mode == Sampling::Assembly {
                    Sampling::Compact
                } else if matches!(mode, Sampling::LegacyOpenings | Sampling::LegacyFront) {
                    Sampling::Shared
                } else {
                    mode
                },
            );
        }
        let mut mesh = Mesh::default();
        // Give a plate nose the same chord error as the supporting wall.
        // The smaller inner circle and the contact arc share its vertices.
        let pad = self.pad.as_ref().map(|m| m.pad);
        let k = if let Some(p) = pad {
            let sag = p.wall * (1. - (PI / n as f64).cos());
            (PI / (1. - (sag / p.r).min(1.)).acos()).ceil() as usize
        } else {
            n / 2
        }
        .next_multiple_of(4)
        .max(12);
        let mut angles = Vec::new();
        if let Some((_, t)) = self.joint().filter(|(_, t)| !t.on_profile()) {
            angles = grid(t.r, t.r, t.wall, k, n, 0);
        } else if let Some(p) = pad {
            let sides = (((p.r / p.wall).asin() - (p.bore / p.wall).asin()) * n as f64 / TAU).ceil()
                as usize;
            angles = grid(p.r, p.bore, p.wall, k, n, sides);
        } else if !spokes.is_empty() {
            angles.extend_from_slice(spokes);
        } else {
            angles.extend((0..n).map(|i| TAU * i as f64 / n as f64));
        }
        // Keep the shared circumferential grid (including fits). In a
        // mixed adaptive scene, spend the remaining chord allowance on
        // the actual quarter-round radius, not the largest part.
        let allowance = quality
            .adaptive
            .filter(|_| mode == Sampling::Compact && self.pad.is_none() && self.joint.is_none())
            .map(|sag| sag - self.radius * (1. - (PI / n as f64).cos()));
        let assembly = quality
            .adaptive
            .filter(|_| mode == Sampling::Assembly)
            .map(|s| self.assembly_steps(self.round_weight(), n, s));
        let steps = |b: &Band| match &assembly {
            Some(plan) => plan(b),
            None => rounds::Round::inscribed(b.samples(allowance, (n / 8).max(3))),
        };
        let count = self.bands.iter().map(|b| steps(b).steps).sum::<usize>();
        if count * angles.len() * 2 > 1_000_000 {
            return Err("revolved profile exceeds mesh budget".into());
        }
        let grips = if let Some((_, t)) = self.joint().filter(|(_, t)| t.on_profile()) {
            let (k, steps) = if t.curve.is_some() {
                // Match the section and path samples of a cylindrical seat.
                (k, n)
            } else {
                enclosure::Detail {
                    n,
                    r: self.radius,
                    mode,
                }
                .grip(t)?
            };
            if k * (steps + 1) + count * angles.len() > 500_000 {
                return Err("attachment exceeds mesh budget".into());
            }
            Some(t.skin(&mut mesh, k, steps))
        } else {
            None
        };
        let start = self.bands[0].a;
        let first = ring(&mut mesh, start, &angles);
        let mut prev = first.clone();
        let mut windows = Windows::default();
        for (i, b) in self.bands.iter().enumerate() {
            if let Some(mount) = self
                .pad
                .as_deref()
                .filter(|p| (p.first..p.first + p.contact.len()).contains(&i))
            {
                if i == mount.first {
                    let end = mount.contact.last().unwrap().band.b;
                    let next = if i + mount.contact.len() == self.bands.len() && end == start {
                        first.clone()
                    } else {
                        ring(&mut mesh, end, &angles)
                    };
                    windows.nose = mount.bridge(&mut mesh, &prev, &next, &angles, k, n);
                    prev = next;
                }
                continue;
            }
            let parts = steps(b);
            for j in 1..=parts.steps {
                let pt = parts.at(b, j);
                let next = if i + 1 == self.bands.len() && pt == start {
                    first.clone()
                } else {
                    ring(&mut mesh, pt, &angles)
                };
                if let Some((ids, arc)) = self.joint().filter(|(ids, _)| ids.contains(&i)) {
                    if let Some(contacts) = &grips {
                        if ids[0] == ids[1] {
                            let middle = ring(&mut mesh, [b.radius(arc.z), arc.z], &angles);
                            endpoint(&mut mesh, &prev, &middle, &contacts[0], false)?;
                            endpoint(&mut mesh, &middle, &next, &contacts[1], true)?;
                        } else {
                            let high = ids[1] == i;
                            endpoint(&mut mesh, &prev, &next, &contacts[usize::from(high)], high)?;
                        }
                    } else {
                        arc.bridge(
                            &mut mesh,
                            &prev,
                            &next,
                            k,
                            if arc.curve.is_some() { n } else { n / 2 },
                        )
                    }
                } else if self
                    .pad
                    .as_ref()
                    .and_then(|m| m.drill.as_ref())
                    .is_some_and(|(id, _)| *id == i)
                {
                    let split = angles.len() - n / 2;
                    windows.cavity = [&next, &prev]
                        .map(|v| v[split..].iter().chain(&v[..=split]).copied().collect());
                } else {
                    strip(&mut mesh, &prev, &next)
                }
                prev = next;
            }
        }
        if let Some(m) = self.pad.as_deref() {
            if let Some((idx, _)) = &m.drill {
                windows.connect(&mut mesh, m, self.bands[*idx], n, self.radius, mode)?;
            }
        }
        Ok(mesh)
    }
}
// Each end bounds one hole in its own surface of revolution.
// Both rims and their adjacent strips use the exact same vertex IDs.
fn endpoint(m: &mut Mesh, lo: &[u32], hi: &[u32], trim: &[u32], upper: bool) -> Result<()> {
    let row = |ids: &[u32]| -> Row {
        let n = ids.len();
        (0..=n)
            .map(|i| (ids[(i + n / 2) % n], TAU * i as f64 / n as f64 - PI))
            .collect()
    };
    let boundary = |ids: Vec<u32>| -> Row {
        ids.into_iter()
            .map(|id| {
                let [x, y, _] = m.vertices[id as usize];
                (id, y.atan2(x))
            })
            .collect()
    };
    let (a, b) = enclosure::split(trim);
    let (l, u) = if upper {
        (boundary(b), boundary(a))
    } else {
        (boundary(a), boundary(b))
    };
    let width = l.iter().chain(&u).map(|q| q.1.abs()).fold(0., f64::max);
    gaps(
        m,
        [&row(lo), &row(hi)],
        &[(l, u)],
        width,
        Stitch::Front(Some(0.)),
        false,
    )
}
impl Tube {
    fn skin(self, m: &mut Mesh, k: usize, steps: usize) -> [Vec<u32>; 2] {
        let mut prev = vec![];
        let mut bottom = vec![];
        let rays = (0..k)
            .map(|i| {
                let (s, c) = (TAU * i as f64 / k as f64 - HALF).sin_cos();
                let (q, y) = (self.r * c, self.r * s);
                (q, y, self.ends(q, y))
            })
            .collect::<Vec<_>>();
        for j in 0..=steps {
            let t = 2. * j as f64 / steps as f64 - 1.;
            let base = m.vertices.len() as u32;
            m.vertices.extend(rays.iter().map(|&(q, y, end)| {
                self.point(
                    if self.symmetric() {
                        t * end[1]
                    } else {
                        end[0] + j as f64 / steps as f64 * (end[1] - end[0])
                    },
                    q,
                    y,
                )
            }));
            let row = (base..base + k as u32).collect::<Vec<_>>();
            if j == 0 {
                bottom = row.clone()
            } else {
                strip(m, &prev, &row)
            }
            prev = row;
        }
        [bottom, prev]
    }
    fn bridge(self, m: &mut Mesh, a: &[u32], b: &[u32], k: usize, steps: usize) {
        let [bottom, top] = self.skin(m, k, steps);
        // The two branches of each opening meet at the transverse extrema.
        // Continue these vertices around the back to avoid hanging nodes.
        let mut rails = [Vec::new(), Vec::new()];
        for (target, row) in [&bottom, &top].into_iter().enumerate() {
            let z = m.vertices[row[0] as usize][2];
            for &id in &a[k / 2 + 1..] {
                let [x, y, _] = m.vertices[id as usize];
                rails[target].push(m.vertices.len() as u32);
                m.vertices.push([x, y, z]);
            }
        }
        let column = |i: usize| {
            if i <= k / 2 {
                let j = (k - i) % k;
                [a[i], bottom[i], bottom[j], top[j], top[i], b[i]]
            } else {
                let [u, v] = rails.each_ref().map(|r| r[i - k / 2 - 1]);
                [a[i], u, u, v, v, b[i]]
            }
        };
        for i in 0..a.len() {
            let x = column(i);
            let y = column((i + 1) % a.len());
            for j in [0, 2, 4] {
                quad(m, [x[j], y[j], y[j + 1], x[j + 1]])
            }
        }
    }
}

fn push(m: &mut Mesh, mut tri: [u32; 3], reverse: bool) {
    if tri[0] == tri[1] || tri[1] == tri[2] || tri[0] == tri[2] {
        return;
    }
    if reverse {
        tri.swap(1, 2)
    }
    m.faces.push(tri)
}

// Advance the point with the smaller current angle. Comparing future
// angles instead can take a diagonal through a neighbouring opening.
pub(super) fn zipper(m: &mut Mesh, a: &[(u32, f64)], b: &[(u32, f64)], reverse: bool) {
    let (mut i, mut j) = (0, 0);
    while i + 1 < a.len() || j + 1 < b.len() {
        let (x, y) = (a[i].0, b[j].0);
        let tri = if j + 1 == b.len() || i + 1 < a.len() && a[i].1 <= b[j].1 {
            i += 1;
            [x, a[i].0, y]
        } else {
            j += 1;
            [x, b[j].0, y]
        };
        push(m, tri, reverse)
    }
}

fn grid(r: f64, core: f64, wall: f64, k: usize, n: usize, side: usize) -> Vec<f64> {
    let beta = (r / wall).asin();
    let alpha = (core / wall).asin();
    let mut angles = vec![];
    for i in 0..side {
        angles.push(-beta + (beta - alpha) * i as f64 / side as f64)
    }
    if core > 0. {
        for i in 0..k / 2 {
            let phi = TAU * i as f64 / k as f64 - HALF;
            angles.push((core * phi.sin() / wall).asin())
        }
    }
    for i in 0..side {
        angles.push(alpha + (beta - alpha) * i as f64 / side as f64)
    }
    angles.extend((0..n).map(|i| beta + (TAU - 2. * beta) * i as f64 / n as f64));
    angles
}

// A half cylinder is single-valued in (y,z). Even when the radial normal
// points outward, a triangle with negative X projection can cross a bore.
// A complete revolution has no such projection on its back half.
#[derive(Clone, Copy)]
enum Stitch {
    Greedy,
    Radial(f64),
    Front(Option<f64>),
}
impl Stitch {
    fn front(origin: Option<f64>, mode: Sampling) -> Self {
        match (mode, origin) {
            (Sampling::LegacyFront, Some(x)) => Self::Radial(x),
            _ => Self::Front(origin),
        }
    }
}

// Two curved rows need not be visible from every vertex on the
// opposite row. Find a monotone strip with outward-facing triangles
// and the smallest total squared angle across its diagonals.
fn opening(
    m: &mut Mesh,
    a: &[(u32, f64)],
    b: &[(u32, f64)],
    stitch: Stitch,
    reverse: bool,
) -> Result<()> {
    let (center, projected) = match stitch {
        Stitch::Greedy => {
            zipper(m, a, b, reverse);
            return Ok(());
        }
        Stitch::Radial(x) => (Some(x), false),
        Stitch::Front(x) => (x, true),
    };
    let front = |i: u32, j: u32, k: u32| {
        let [p, q, r] = [i, j, k].map(|id| m.vertices[id as usize]);
        let [x, y, _] = crate::mesh::cross(crate::mesh::sub(q, p), crate::mesh::sub(r, p));
        let radial =
            |origin: f64| x * (p[0] + q[0] + r[0] - 3. * origin) + y * (p[1] + q[1] + r[1]) > 0.;
        (!projected || x > 0.) && center.is_none_or(radial)
    };
    let mut take_a = vec![false; a.len() * b.len()];
    let mut costs = vec![f64::INFINITY; b.len()];
    costs[0] = 0.;
    for (i, &(x, alpha)) in a.iter().enumerate() {
        for (j, &(y, beta)) in b.iter().enumerate() {
            if i == 0 && j == 0 {
                continue;
            }
            let l = if i > 0 && costs[j].is_finite() && front(a[i - 1].0, x, y) {
                costs[j]
            } else {
                f64::INFINITY
            };
            let r = if j > 0 && costs[j - 1].is_finite() && front(x, y, b[j - 1].0) {
                costs[j - 1]
            } else {
                f64::INFINITY
            };
            take_a[i * b.len() + j] = l <= r;
            costs[j] = l.min(r) + (alpha - beta).powi(2);
        }
    }
    let (mut i, mut j) = (a.len() - 1, b.len() - 1);
    if !costs[j].is_finite() {
        return Err("cannot stitch the two openings without a fold at this resolution".into());
    }
    while i + j > 0 {
        let (x, y) = (a[i].0, b[j].0);
        if take_a[i * b.len() + j] {
            i -= 1;
            push(m, [a[i].0, x, y], reverse);
        } else {
            j -= 1;
            push(m, [x, y, b[j].0], reverse);
        }
    }
    Ok(())
}
#[derive(Default)]
struct Windows {
    nose: [Vec<u32>; 2],
    cavity: [Vec<u32>; 2],
}
impl Windows {
    fn connect(
        self,
        m: &mut Mesh,
        mount: &Mount,
        inside: Band,
        n: usize,
        radius: f64,
        mode: Sampling,
    ) -> Result<()> {
        let p = mount.pad;
        let mut holes = [vec![], vec![]];
        for c in mount.cuts() {
            let (r, z) = (c.diameter.mm() / 2., c.z.mm());
            let steps = ((n as f64 * (r / radius).sqrt() * 1.5).ceil() as usize)
                .next_multiple_of(4)
                .max(16);
            let rims = [None, Some(inside)].map(|band| {
                let base = m.vertices.len() as u32;
                m.vertices.extend((0..steps).map(|j| {
                    let (s, h) = (TAU * j as f64 / steps as f64).sin_cos();
                    p.port(band, -r * h, z - r * s)
                }));
                (base..base + steps as u32).collect::<Vec<_>>()
            });
            strip(m, &rims[0], &rims[1]);
            for (list, ring) in holes.iter_mut().zip(rims) {
                list.push(ring);
            }
        }
        for (j, ([lo, hi], openings)) in [self.nose, self.cavity].into_iter().zip(holes).enumerate()
        {
            let reverse = j == 1;
            let origin = if reverse { 0. } else { p.x };
            let angle = |id: u32| {
                let [x, y, _] = m.vertices[id as usize];
                (id, y.atan2(x - origin))
            };
            let row = |ids: Vec<u32>| {
                let mut v = ids.into_iter().map(angle).collect::<Vec<_>>();
                if reverse {
                    v[0].1 = -PI;
                    v.last_mut().unwrap().1 = PI;
                }
                v
            };
            let (bottom, top) = (row(lo), row(hi));
            let mut windows = vec![];
            let mut largest: f64 = 0.;
            for ids in openings {
                let edge = ids.into_iter().map(angle).collect::<Vec<_>>();
                let peak = edge
                    .iter()
                    .enumerate()
                    .max_by(|(_, a), (_, b)| a.1.total_cmp(&b.1))
                    .unwrap()
                    .0;
                largest = largest.max(edge[peak].1);
                let mirror = (edge.len() + edge.len() / 2 - peak) % edge.len();
                let line = |back: bool| {
                    let mut pos = mirror;
                    let mut v = vec![edge[pos]];
                    while pos != peak {
                        pos = (pos + if back { edge.len() - 1 } else { 1 }) % edge.len();
                        v.push(edge[pos]);
                    }
                    v
                };
                windows.push((line(false), line(true)));
            }
            // Meet adjacent openings at a common angle on both sides.
            // A direct diagonal from a small hole to a large one can
            // travel several chords through the supporting surface.
            for (lower, upper) in &mut windows {
                let &(id, beta) = lower.last().unwrap();
                let z = m.vertices[id as usize][2];
                let r = if reverse { inside.radius(z) } else { p.r };
                let pitch = if reverse {
                    TAU / n as f64
                } else {
                    PI / (bottom.len() - 1) as f64
                };
                let steps = ((largest - beta) / pitch - 1e-10).ceil() as usize;
                let mut left = Vec::with_capacity(steps);
                for i in 1..=steps {
                    let a = beta + (largest - beta) * i as f64 / steps as f64;
                    let (s, c) = a.sin_cos();
                    let idx = m.vertices.len() as u32;
                    m.vertices
                        .extend([[origin + r * c, r * s, z], [origin + r * c, -r * s, z]]);
                    lower.push((idx, a));
                    upper.push((idx, a));
                    left.push((idx + 1, -a));
                }
                for side in [lower, upper] {
                    side.splice(0..0, left.iter().rev().copied());
                }
            }
            gaps(
                m,
                [&bottom, &top],
                &windows,
                largest,
                if mode == Sampling::LegacyOpenings {
                    Stitch::Greedy
                } else if reverse {
                    Stitch::Radial(origin)
                } else {
                    Stitch::front(Some(origin), mode)
                },
                reverse,
            )?;
        }
        Ok(())
    }
}

type Row = Vec<(u32, f64)>;
fn gaps(
    m: &mut Mesh,
    [bottom, top]: [&Row; 2],
    windows: &[(Row, Row)],
    largest: f64,
    stitch: Stitch,
    reverse: bool,
) -> Result<()> {
    let left = bottom
        .partition_point(|x| x.1 < -largest - 1e-10)
        .checked_sub(1)
        .ok_or("cut reaches left wall seam")?;
    let right = bottom.partition_point(|x| x.1 <= largest + 1e-10);
    if right >= bottom.len() {
        return Err("cut reaches right wall seam".into());
    }
    zipper(m, &bottom[..=left], &top[..=left], reverse);
    zipper(m, &bottom[right..], &top[right..], reverse);
    let mut last = &bottom[left..=right];
    for (lower, upper) in windows {
        opening(m, last, lower, stitch, reverse)?;
        push(m, [bottom[left].0, lower[0].0, last[0].0], !reverse);
        push(
            m,
            [
                bottom[right].0,
                last.last().unwrap().0,
                lower.last().unwrap().0,
            ],
            !reverse,
        );
        // Only a rectangular root has two distinct endpoints on each side.
        push(m, [bottom[left].0, lower[0].0, upper[0].0], reverse);
        push(
            m,
            [
                bottom[right].0,
                upper.last().unwrap().0,
                lower.last().unwrap().0,
            ],
            reverse,
        );
        last = upper;
    }
    opening(m, last, &top[left..=right], stitch, reverse)?;
    push(m, [bottom[left].0, top[left].0, last[0].0], !reverse);
    push(
        m,
        [bottom[right].0, last.last().unwrap().0, top[right].0],
        !reverse,
    );
    Ok(())
}
