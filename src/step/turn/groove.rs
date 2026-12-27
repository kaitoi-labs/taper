//! A trimmed support, an offset floor per loop and one sweep per authored edge.
//! The display triangles play no part in the fit. Split at every polynomial
//! span in the rail and section before interpolating the normal offsets.
use super::*;
use crate::sweep::route::{
    groove::{Body as Relief, Loop},
    rib::{wall, Wall},
};
type Pair = [f64; 2];

struct Axis {
    breaks: Vec<f64>,
    degree: usize,
}
impl Axis {
    fn new(lo: f64, hi: f64, cuts: &[f64], step: f64, degree: usize) -> Result<Self> {
        let mut breaks = vec![lo];
        for c in cuts
            .iter()
            .copied()
            .filter(|&q| q > lo + 1e-9 && q < hi - 1e-9)
            .chain([hi])
        {
            let a = *breaks.last().unwrap();
            let n = (((c - a) / step).ceil() as usize).max(1);
            if n > 128 || n + breaks.len() > 257 {
                return Err("groove STEP fit exceeds the span budget".into());
            }
            breaks.extend((1..=n).map(|i| a + (c - a) * i as f64 / n as f64));
        }
        Ok(Self { breaks, degree })
    }
    fn basis(&self) -> fit::Basis {
        let n = self.degree;
        let mut basis = fit::knots_for((self.breaks.len() - 1) * n + 1, n);
        basis.2 = self
            .breaks
            .iter()
            .map(|&x| real(x))
            .collect::<Vec<_>>()
            .join(",");
        basis
    }
    fn net(&self, at: impl Fn(f64) -> Vec<Point>) -> Vec<Vec<Point>> {
        let mut rows = Vec::new();
        for ab in self.breaks.windows(2) {
            let n = self.degree;
            let poles = fit::interpolate(n, |t, row| {
                row.extend(at(ab[0] + (ab[1] - ab[0]) * t).into_iter().flatten())
            });
            let skip = usize::from(!rows.is_empty());
            rows.extend(
                poles
                    .into_iter()
                    .skip(skip)
                    .map(|v| v[n + 1..].as_chunks::<3>().0.to_vec()),
            );
        }
        rows
    }
}
struct Net {
    poles: Vec<Vec<Point>>,
    u: fit::Basis,
    v: fit::Basis,
}
impl Net {
    fn surface(&self, w: &mut Writer) -> Id {
        let ids = self
            .poles
            .iter()
            .map(|col| {
                let row: Vec<_> = col.iter().map(|&p| w.point(p)).collect();
                format!("({})", refs(&row))
            })
            .collect::<Vec<_>>()
            .join(",");
        w.knot_surface(&ids, &self.u, &self.v)
    }
    fn edge(&self, w: &mut Writer, vertices: [Id; 2], along: bool, last: bool) -> Id {
        let idx = |n| if last { n - 1 } else { 0 };
        let (points, basis) = if along {
            (
                self.poles
                    .iter()
                    .map(|c| w.point(c[idx(c.len())]))
                    .collect::<Vec<_>>(),
                &self.u,
            )
        } else {
            (
                self.poles[idx(self.poles.len())]
                    .iter()
                    .map(|p| w.point(*p))
                    .collect(),
                &self.v,
            )
        };
        w.spline_basis(vertices[0], vertices[1], &points, basis)
    }
}
struct Surface<'a> {
    wall: Wall<'a>,
    heights: Vec<f64>,
    sign: f64,
}
const QUARTERS: [f64; 10] = [-180., -90., 0., 90., 180., 270., 360., 450., 540., 630.];

impl Surface<'_> {
    // Offset lofts need finer angular spans than constant-radius cylinders.
    fn sector(&self) -> f64 {
        if matches!(self.wall, Wall::Loft(_, _)) {
            11.25
        } else {
            22.5
        }
    }
    fn rise(&self) -> f64 {
        match self.wall {
            Wall::Round(_) => f64::INFINITY,
            // Keep every profile break. Scale the extra sampling on long lofts.
            Wall::Loft(_, v) => ((v[v.len() - 1][2] - v[0][2]) / 100.).max(5.),
        }
    }
    fn point(&self, [a, z]: Pair, d: f64) -> Point {
        let [p, n] = self.wall.sample(a, z);
        let mut q = std::array::from_fn(|i| p[i] - d * n[i]);
        q[0] *= self.sign;
        q
    }
    fn patch(&self, [u0, u1]: Pair, [z0, z1]: Pair, d: f64) -> Result<Net> {
        let exact = d == 0. && matches!(self.wall, Wall::Loft(r, _) if r.crown.is_some());
        let u = Axis::new(
            u0,
            u1,
            &QUARTERS,
            if exact { 90. } else { self.sector() },
            if exact { 3 } else { 8 },
        )?;
        let v = Axis::new(
            z0,
            z1,
            &self.heights,
            if d == 0. { f64::INFINITY } else { self.rise() },
            if matches!(self.wall, Wall::Round(_)) {
                1
            } else if d == 0. {
                3
            } else {
                8
            },
        )?;
        let poles = u.net(|a| {
            v.net(|z| vec![self.point([a, z], d)])
                .into_iter()
                .flatten()
                .collect()
        });
        Ok(Net {
            poles,
            u: u.basis(),
            v: v.basis(),
        })
    }
    fn edge(&self, c: &Loop, i: usize) -> Result<Net> {
        let mut cuts = vec![];
        let mut step = 1f64;
        for ring in [&c.edges, &c.floor] {
            let (p, q) = (ring[i], ring[(i + 1) % ring.len()]);
            for (k, knots) in [&QUARTERS[..], &self.heights].iter().enumerate() {
                if q[k] != p[k] {
                    cuts.extend(knots.iter().map(|x| (x - p[k]) / (q[k] - p[k])))
                }
            }
            step = step
                .min(self.sector() / (q[0] - p[0]).abs())
                .min(self.rise() / (q[1] - p[1]).abs());
        }
        cuts.sort_by(f64::total_cmp);
        cuts.dedup_by(|a, b| (*a - *b).abs() < 1e-8);
        let u = Axis::new(0., 1., &cuts, step, 8)?;
        let poles = u.net(|t| {
            let [p, q, r, m, b] = c
                .profile(&self.wall, i, t)
                .map(|[x, y, z]| [self.sign * x, y, z]);
            if c.radius == 0. {
                return vec![p, b];
            }
            let line = |j: f64| std::array::from_fn(|k| m[k] + (b[k] - m[k]) * j / 3.);
            vec![p, q, r, m, line(1.), line(2.), b]
        });
        let v = if c.radius == 0. {
            fit::knots_for(2, 1)
        } else {
            fit::knots_for(7, 3)
        };
        Ok(Net {
            poles,
            u: u.basis(),
            v,
        })
    }
    fn face(&self, w: &mut Writer, faces: &mut Vec<Id>, s: Id, mut bounds: Vec<Ring>) {
        if self.sign < 0. {
            for r in &mut bounds {
                *r = reverse(r)
            }
        }
        faces.push(w.face(s, &bounds, self.sign > 0.))
    }
    fn pocket(&self, w: &mut Writer, faces: &mut Vec<Id>, c: &Loop) -> Result<Ring> {
        let n = c.edges.len();
        let range = |k: usize| {
            c.floor
                .iter()
                .fold([f64::INFINITY, f64::NEG_INFINITY], |[l, h], p| {
                    [l.min(p[k]), h.max(p[k])]
                })
        };
        let floor = self.patch(range(0), range(1), c.depth)?.surface(w);
        let mut top = vec![];
        let mut bottom = vec![];
        let mut rails = vec![];
        let vertices: Vec<_> = (0..n)
            .map(|i| {
                [
                    w.vertex(self.point(c.edges[i], 0.)),
                    w.vertex(self.point(c.floor[i], c.depth)),
                ]
            })
            .collect();
        for i in 0..n {
            let j = (i + 1) % n;
            let net = self.edge(c, i)?;
            let [a, b] =
                [0, 1].map(|k| net.edge(w, [vertices[i][k], vertices[j][k]], true, k == 1));
            let side = net.edge(w, vertices[i], false, false);
            rails.push((a, b, side, net.surface(w)));
            top.push(a);
            bottom.push(b);
            w.check_size()?;
        }
        for (i, &(a, b, side, surface)) in rails.iter().enumerate() {
            self.face(
                w,
                faces,
                surface,
                vec![vec![a, rails[(i + 1) % n].2, -b, -side]],
            );
        }
        self.face(w, faces, floor, vec![bottom]);
        Ok(reverse(&top))
    }
}
impl Writer {
    pub(in crate::step) fn grooved(&mut self, label: &str, b: &Relief, sign: f64) -> Result<Id> {
        let [a, c] = b.seam.unwrap();
        let (wall, z, h, _) = wall(&b.host)?;
        let heights = match wall {
            Wall::Loft(_, v) => v.iter().map(|q| q[2]).collect(),
            _ => vec![],
        };
        let s = Surface {
            wall,
            heights,
            sign,
        };
        let mut faces = vec![];
        let mut holes = vec![];
        for cut in &b.loops {
            holes.push(s.pocket(self, &mut faces, cut)?);
        }
        let nets = [
            s.patch([a, c], [z, h], 0.)?,
            s.patch([c, a + 360.], [z, h], 0.)?,
        ];
        let vertices = [a, c].map(|u| [z, h].map(|v| self.vertex(s.point([u, v], 0.))));
        let rails = [0, 1].map(|i| nets[i].edge(self, vertices[i], false, false));
        let mut low = vec![];
        let mut high = vec![];
        for i in 0..2 {
            let j = 1 - i;
            let e =
                [0, 1].map(|k| nets[i].edge(self, [vertices[i][k], vertices[j][k]], true, k == 1));
            low.push(e[0]);
            high.push(e[1]);
            let mut bounds = vec![vec![e[0], rails[j], -e[1], -rails[i]]];
            if i == 0 {
                bounds.append(&mut holes)
            }
            let surface = nets[i].surface(self);
            s.face(self, &mut faces, surface, bounds);
        }
        let plane = self.plane([0., 0., z], Z, X);
        faces.push(self.face(plane, &[if sign > 0. { reverse(&low) } else { low }], false));
        let plane = self.plane([0., 0., h], Z, X);
        faces.push(self.face(
            plane,
            &[if sign > 0. { high } else { reverse(&high) }],
            true,
        ));
        let shell = self.entity(format!("CLOSED_SHELL('',({}))", refs(&faces)));
        Ok(self.entity(format!("MANIFOLD_SOLID_BREP('{label}',#{shell})")))
    }
}
