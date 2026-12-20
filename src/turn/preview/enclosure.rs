//! Openings are ordered in height, then stitched in a shared wall chart.
//! A flat wall uses Y instead of angle. The tube, drill and pad provide
//! the actual boundary vertices. No proximity welding or remeshing.
use super::*;
use crate::turn::wall::{Hole, Patch, Resolved, Skin};

type Boundary = (Vec<u32>, Vec<u32>);
pub(super) fn split(ring: &[u32]) -> Boundary {
    let mid = ring.len() / 2;
    (
        ring[..=mid].to_vec(),
        std::iter::once(ring[0])
            .chain(ring[mid..].iter().rev().copied())
            .collect(),
    )
}
fn add(m: &mut Mesh, points: impl Iterator<Item = Point>) -> Vec<u32> {
    let start = m.vertices.len() as u32;
    m.vertices.extend(points);
    (start..m.vertices.len() as u32).collect()
}

fn fill(
    m: &mut Mesh,
    skin: Skin,
    [lo, hi]: [&[u32]; 2],
    cuts: Vec<Boundary>,
    reverse: bool,
    mode: Sampling,
) -> Result<()> {
    let row = |ids: &[u32]| -> Row {
        ids.iter()
            .map(|&id| {
                let [x, y, _] = m.vertices[id as usize];
                (
                    id,
                    if skin.radius.is_some() {
                        y.atan2(x - skin.x)
                    } else {
                        y
                    },
                )
            })
            .collect()
    };
    let (bottom, top) = (row(lo), row(hi));
    if cuts.is_empty() {
        zipper(m, &bottom, &top, reverse);
        return Ok(());
    }
    let mut openings = cuts
        .iter()
        .map(|(a, b)| (row(a), row(b)))
        .collect::<Vec<_>>();
    let height = |v: &Row| m.vertices[v[0].0 as usize][2];
    openings.sort_by(|a, b| height(&a.0).total_cmp(&height(&b.0)));
    let width = openings
        .iter()
        .map(|(a, _)| a.last().unwrap().1)
        .fold(0., f64::max);
    let pitch = (top.last().unwrap().1 - top[0].1) / (top.len() - 1) as f64;
    for (lower, upper) in &mut openings {
        let beta = lower.last().unwrap().1;
        let steps = ((width - beta) / pitch - 1e-10).ceil() as usize;
        let square = lower[0].0 != upper[0].0;
        let mut left = [vec![], vec![]];
        for j in 1..=steps {
            let a = beta + (width - beta) * j as f64 / steps as f64;
            let y = skin.radius.map_or(a, |r| r * a.sin());
            let mut pair = |id: u32| {
                let z = m.vertices[id as usize][2];
                let i = m.vertices.len() as u32;
                m.vertices.extend([skin.at(-y, z), skin.at(y, z)]);
                [i, i + 1]
            };
            let [l, r] = pair(lower[0].0);
            let [u, v] = if square { pair(upper[0].0) } else { [l, r] };
            if square {
                let a = left[0].last().copied().unwrap_or(lower[0]).0;
                let b = left[1].last().copied().unwrap_or(upper[0]).0;
                quad(m, [l, a, b, u]);
                quad(m, [lower.last().unwrap().0, r, v, upper.last().unwrap().0]);
            }
            lower.push((r, a));
            upper.push((v, a));
            left[0].push((l, -a));
            left[1].push((u, -a));
        }
        for (side, vertices) in [lower, upper].into_iter().zip(left) {
            side.splice(0..0, vertices.into_iter().rev());
        }
    }
    gaps(
        m,
        [&bottom, &top],
        &openings,
        width,
        Stitch::front(skin.radius.map(|_| skin.x), mode),
        reverse,
    )
}

pub(super) struct Detail {
    pub(super) mode: Sampling,
    pub(super) n: usize,
    pub(super) r: f64,
}
impl Detail {
    fn steps(&self, r: f64, f: f64) -> Result<usize> {
        let s = self.n as f64 * f * (r / self.r).sqrt();
        if s > 2048. {
            return Err("wall feature exceeds mesh budget".into());
        }
        Ok((s.ceil() as usize).next_multiple_of(4).max(16))
    }
    pub(super) fn grip(&self, t: Tube) -> Result<(usize, usize)> {
        let bound = t.bend_scale();
        // Sag from both directions accumulates on the outer arc. Spend
        // the remainder along the bend after rounding the section count.
        let sag = self.r * (1. - (PI / self.n as f64).cos());
        let k0 = self.steps(t.r, 2f64.sqrt())?;
        [k0 - 4, k0, k0 + 4]
            .into_iter()
            .filter_map(|k| {
                let left = sag - t.r * (1. - (PI / k as f64).cos());
                if left <= 0. {
                    return None;
                }
                let n = (HALF / (1. - (left / bound).min(1.)).acos()).ceil() as usize;
                (n <= 1024).then_some((k, n.max(6)))
            })
            .min_by_key(|(k, n)| k * (n + 1))
            .ok_or_else(|| "grip exceeds mesh budget".into())
    }
    fn drill(
        &self,
        m: &mut Mesh,
        h: Hole,
        skins: [Skin; 2],
        inner: &mut Vec<Boundary>,
    ) -> Result<Boundary> {
        // At the transverse extrema a radial chord error moves the trim
        // by 1/cos(angle) along its supporting wall. Refine only this
        // rim, including the opposite end of the same passage.
        let factor = skins
            .iter()
            .filter_map(|s| s.radius)
            .map(|r| {
                let cosine = (1. - (h.r / r).powi(2)).sqrt();
                1.02 / cosine.sqrt()
            })
            .fold(1.12, f64::max);
        let n = self.steps(h.r, factor)?;
        let rims = skins.map(|skin| {
            add(
                m,
                (0..n).map(|j| {
                    let (s, c) = (TAU * j as f64 / n as f64).sin_cos();
                    skin.at(-h.r * c, h.z - h.r * s)
                }),
            )
        });
        strip(m, &rims[0], &rims[1]);
        inner.push(split(&rims[1]));
        Ok(split(&rims[0]))
    }
    fn mount(&self, m: &mut Mesh, p: Pad, wall: Skin, cuts: Vec<Boundary>) -> Result<Boundary> {
        let k = self.steps(p.r, 1.)? / 2;
        let [[lo, a], [hi, b]] = [p.low, p.high].map(|z| {
            let nose = add(
                m,
                (0..=k).map(|i| {
                    let (s, c) = (PI * i as f64 / k as f64 - HALF).sin_cos();
                    [p.x + p.r * c, p.r * s, z]
                }),
            );
            let step = if wall.radius.is_some() { 1 } else { k };
            let root = add(
                m,
                (0..=k)
                    .step_by(step)
                    .map(|i| wall.at(p.r * (PI * i as f64 / k as f64 - HALF).sin(), z)),
            );
            let ys = |row: &[u32]| -> Row {
                row.iter()
                    .map(|&id| (id, m.vertices[id as usize][1]))
                    .collect()
            };
            zipper(m, &ys(&root), &ys(&nose), z == p.high);
            [root, nose]
        });
        let last = lo.len() - 1;
        quad(m, [lo[0], a[0], b[0], hi[0]]);
        quad(m, [a[k], lo[last], hi[last], b[k]]);
        fill(m, p.nose(), [&a, &b], cuts, false, self.mode)?;
        Ok((lo, hi))
    }
}

impl Resolved {
    pub(crate) fn mesh(&self, n: usize, mode: Sampling) -> Result<Mesh> {
        let mut m = Mesh::default();
        let detail = Detail {
            mode,
            n,
            r: self.plan.width.mm() / 2.,
        };
        let mut outer = vec![];
        let mut inner = vec![];
        let [wall, back] = self.skins;
        for patch in &self.sides {
            match patch {
                Patch::Hole(h) => outer.push(detail.drill(&mut m, *h, self.skins, &mut inner)?),
                Patch::Pad(p, cuts) => {
                    let ports = cuts
                        .iter()
                        .map(|&h| detail.drill(&mut m, h, [p.nose(), back], &mut inner))
                        .collect::<Result<_>>()?;
                    outer.push(detail.mount(&mut m, *p, wall, ports)?)
                }
                Patch::Grip(t) => {
                    let (k, steps) = detail.grip(*t)?;
                    if m.vertices.len() + k * (steps + 1) > 500_000 {
                        return Err("wall mesh budget exceeded".into());
                    }
                    let [a, b] = t.skin(&mut m, k, steps);
                    outer.push(split(&a));
                    let (upper, lower) = split(&b);
                    outer.push((lower, upper));
                }
            }
        }
        let mut rim = vec![];
        for (i, cuts) in [outer, inner].into_iter().enumerate() {
            let inside = i == 1;
            let (base, r, depth) = self.section(inside);
            let (points, end) = match depth {
                Some(d) => (crate::outline::rectangle(-r, r, d, 0., 0.), 1),
                None => (
                    (0..n)
                        .map(|i| {
                            let (s, c) = (TAU * i as f64 / n as f64 - HALF).sin_cos();
                            [r * c, r * s]
                        })
                        .collect(),
                    n / 2,
                ),
            };
            let [lo, hi] = [base, self.plan.height.mm()]
                .map(|z| add(&mut m, points.iter().map(|&[x, y]| [x, y, z])));
            fill(
                &mut m,
                self.skins[i],
                [&lo[..=end], &hi[..=end]],
                cuts,
                inside,
                mode,
            )?;
            let center = m.vertices.len() as u32;
            m.vertices.push([0., 0., base]);
            for j in 0..points.len() {
                let k = (j + 1) % points.len();
                if j >= end {
                    let (u, v) = if inside { (k, j) } else { (j, k) };
                    quad(&mut m, [lo[u], lo[v], hi[v], hi[u]])
                }
                push(&mut m, [center, lo[j], lo[k]], !inside);
            }
            rim.push(hi);
        }
        strip(&mut m, &rim[0], &rim[1]);
        Ok(m)
    }
}
