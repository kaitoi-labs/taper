//! Build the mount, including the sloping flanks between wall and nose.
use super::*;

impl Mount {
    pub(super) fn bridge(
        &self,
        m: &mut Mesh,
        bottom: &[u32],
        top: &[u32],
        angles: &[f64],
        k: usize,
        n: usize,
    ) -> [Vec<u32>; 2] {
        let p = self.pad;
        let contact = angles.len() - n;
        let mid = k / 2;
        let core = if p.bore == 0. { 0 } else { mid };
        let side = (contact - core) / 2;
        let cap = |m: &mut Mesh, wall: &[u32], z: f64, reverse: bool| {
            let add = |m: &mut Mesh, x, y| {
                m.vertices.push([x, y, z]);
                (m.vertices.len() - 1) as u32
            };
            let mut nose = vec![];
            let mut hole = vec![];
            if core == 0 {
                hole = vec![add(m, p.x, 0.); k];
            }
            for i in 0..k {
                let (s, c) = (TAU * i as f64 / k as f64 - HALF).sin_cos();
                if i <= mid {
                    nose.push(add(m, p.x + p.r * c, p.r * s))
                }
                if core > 0 {
                    hole.push(add(m, p.x + p.bore * c, p.bore * s))
                }
            }
            // A fan to the nose centre can run through a convex wall.
            // Join matching Y coordinates instead, including on unpierced pads.
            // Fan each shoulder from its outer corner, leaving one
            // unsplit edge where it meets the half disk.
            let mut back = vec![nose[0]; side];
            back.extend((0..=core).map(|i| hole[(k - i) % k]));
            back.resize(contact + 1, nose[mid]);
            for (a, b, flip) in [
                (&nose[..], &hole[..=mid], reverse),
                (&wall[..=contact], &back[..], !reverse),
            ] {
                for j in 0..a.len() - 1 {
                    push(m, [a[j], a[j + 1], b[j + 1]], flip);
                    push(m, [a[j], b[j + 1], b[j]], flip);
                }
            }
            (nose, hole)
        };
        let at = |r| grid(p.r, p.bore, r, k, n, side);
        let first = self.contact[0];
        let last = *self.contact.last().unwrap();
        let end = |m: &mut Mesh, r, z, rev| {
            let theta = at(r);
            let wall = ring(m, [r, z], &theta);
            let (nose, hole) = cap(m, &wall, z, rev);
            (wall, theta, nose, hole)
        };
        let (lo, a, x, u) = end(m, first.at(0.)[0], p.low, true);
        let (hi, b, y, v) = end(m, last.at(1.)[0], p.high, false);

        // Rotate complete rings to the common back meridian. Inside
        // the contact interval only stitch the uncovered arc.
        let join = |m: &mut Mesh, l: &[u32], a: &[f64], h: &[u32], b: &[f64], open: bool| {
            let start = if open { contact } else { 0 };
            if a == b {
                for i in start..l.len() {
                    let j = (i + 1) % l.len();
                    quad(m, [l[i], l[j], h[j], h[i]])
                }
            } else {
                let row = |ids: &[u32], theta: &[f64]| {
                    let len = ids.len();
                    let offset = if open { contact } else { len - n / 2 };
                    (offset..=offset + len - start)
                        .map(|j| {
                            (
                                ids[j % len],
                                theta[j % len] + if j >= len { TAU } else { 0. },
                            )
                        })
                        .collect::<Vec<_>>()
                };
                zipper(m, &row(l, a), &row(h, b), false);
            }
        };
        let pieces = |band: Band| {
            if band.center.is_some() {
                (n / 8).max(3)
            } else {
                1
            }
        };
        let mut prev = bottom.to_vec();
        for i in 1..pieces(first.band) {
            let next = ring(
                m,
                first
                    .band
                    .at(first.start * i as f64 / pieces(first.band) as f64),
                angles,
            );
            strip(m, &prev, &next);
            prev = next;
        }
        join(m, &prev, angles, &lo, &a, false);
        let mut prev = hi.clone();
        let mut theta = &b[..];
        for i in 1..pieces(last.band) {
            let next = ring(
                m,
                last.band
                    .at(last.end + (1. - last.end) * i as f64 / pieces(last.band) as f64),
                angles,
            );
            join(m, &prev, theta, &next, angles, false);
            prev = next;
            theta = angles;
        }
        join(m, &prev, theta, top, angles, false);

        let mut root = [vec![lo[0]], vec![lo[contact]]];
        let (mut prev, mut theta) = (lo, a);
        for (index, span) in self.contact.iter().enumerate() {
            let delta = |[r, _]: Rz| (p.r / r).asin();
            let steps = pieces(span.band).max(
                ((delta(span.at(0.)) - delta(span.at(1.))).abs() * n as f64 / TAU).ceil() as usize,
            );
            for j in 1..=steps {
                if index + 1 == self.contact.len() && j == steps {
                    break;
                }
                let pt = span.at(j as f64 / steps as f64);
                let alpha = at(pt[0]);
                let mut row = vec![ring(m, pt, &alpha[..1])[0]; contact];
                row.extend(ring(m, pt, &alpha[contact..]));
                join(m, &prev, &theta, &row, &alpha, true);
                root[0].push(row[0]);
                root[1].push(row[contact]);
                prev = row;
                theta = alpha;
            }
        }
        join(m, &prev, &theta, &hi, &b, true);
        root[0].push(hi[0]);
        root[1].push(hi[contact]);
        if self.drill.is_none() {
            for i in 0..mid {
                quad(m, [x[i], x[i + 1], y[i + 1], y[i]])
            }
        }
        if root[0].len() == 2 {
            quad(m, [x[mid], prev[contact], hi[contact], y[mid]]);
            quad(m, [prev[0], x[0], y[0], hi[0]]);
        } else {
            flank(m, &root[1], x[mid], y[mid], true);
            flank(m, &root[0], x[0], y[0], false);
        }
        if p.bore > 0. {
            strip(m, &v, &u)
        }
        if self.drill.is_some() {
            [x, y]
        } else {
            Default::default()
        }
    }
}

// In the XZ plane, pop recessed corners until only the convex
// envelope of the wall remains. Split the two fans at its summit.
fn flank(m: &mut Mesh, wall: &[u32], lo: u32, hi: u32, reverse: bool) {
    let mut chain = Vec::<u32>::new();
    for &c in wall {
        while chain.len() >= 2 {
            let a = chain[chain.len() - 2];
            let b = *chain.last().unwrap();
            let [[x, _, z], [u, _, v], [r, _, s]] = [a, b, c].map(|i| m.vertices[i as usize]);
            if (u - x) * (s - z) >= (r - x) * (v - z) {
                break;
            }
            push(m, [a, c, b], reverse);
            chain.pop();
        }
        chain.push(c);
    }
    let peak = (0..chain.len())
        .max_by(|&i, &j| {
            m.vertices[chain[i] as usize][0].total_cmp(&m.vertices[chain[j] as usize][0])
        })
        .unwrap();
    push(m, [chain[peak], lo, hi], reverse);
    for (i, w) in chain.windows(2).enumerate() {
        push(m, [w[0], if i < peak { lo } else { hi }, w[1]], reverse)
    }
}
