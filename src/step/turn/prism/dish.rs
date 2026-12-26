//! Leaning walls under a lifted top. Every wall is one ruled spline face
//! between the matching edges of two levels.
use super::*;
use crate::turn::Dish;

impl Writer {
    pub(crate) fn dish(&mut self, label: &str, d: &Dish, mirror: bool) -> Result<Id> {
        let reflect = |[x, y, z]: Point| [x, if mirror { -y } else { y }, z];
        let (n, last) = (d.count(), d.rows() - 1);
        let mut graph = Graph::default();
        // One loop of edges per level, then the lines that join the corners.
        let mut rings = vec![];
        for level in 0..=last {
            let mut ring = vec![];
            for k in 0..n {
                let trace = if d.follows(level) {
                    Trace::Smooth
                } else {
                    Trace::Line
                };
                let edge = graph.edge(self, |t| reflect(d.at(level, k, t)), trace)?;
                ring.push(edge.ok_or("collapsed loft edge")?);
            }
            rings.push(ring);
        }
        let mut faces = vec![];
        let turn = |ring: Ring| if mirror { reverse(&ring) } else { ring };
        for level in 1..=last {
            let mut posts = vec![];
            for k in 0..n {
                let (a, b) = (d.at(level - 1, k, 0.), d.at(level, k, 0.));
                let line = |t: f64| std::array::from_fn(|i| a[i] + t * (b[i] - a[i]));
                let edge = graph.edge(self, |t| reflect(line(t)), Trace::Line)?;
                posts.push(edge.ok_or("collapsed loft edge")?);
            }
            for k in 0..n {
                let ring = vec![
                    rings[level - 1][k],
                    posts[(k + 1) % n],
                    -rings[level][k],
                    -posts[k],
                ];
                let surface = self.ruled(d, level, k, mirror);
                faces.push(self.face(surface, &[turn(ring)], true));
            }
        }
        let base = self.plane([0., 0., d.at(0, 0, 0.)[2]], Z, X);
        faces.push(self.face(base, &[turn(reverse(&rings[0]))], false));
        let high = d.heights().last().unwrap();
        let top = self.deck(d.poles(), high, mirror);
        faces.push(self.face(top, &[turn(rings.pop().unwrap())], true));
        let shell = self.entity(format!("CLOSED_SHELL('',({}))", refs(&faces)));
        Ok(self.entity(format!("MANIFOLD_SOLID_BREP('{label}',#{shell})")))
    }
    fn ruled(&mut self, d: &Dish, level: usize, k: usize, mirror: bool) -> Id {
        let raise = |mut p: Vec<Point>, n: usize| {
            // A straight edge below a curved one takes the same degree.
            while p.len() < n {
                let m = p.len();
                p = (0..=m)
                    .map(|i| {
                        let s = i as f64 / m as f64;
                        let (a, b) = (p[i.saturating_sub(1)], p[i.min(m - 1)]);
                        std::array::from_fn(|j| s * a[j] + (1. - s) * b[j])
                    })
                    .collect();
            }
            p
        };
        let (low, high) = (d.curve(level - 1, k), d.curve(level, k));
        let n = low.len().max(high.len());
        let (low, high) = (raise(low, n), raise(high, n));
        let mut rows: Vec<_> = (0..n)
            .map(|i| {
                let pair = [low[i], high[i]]
                    .map(|[x, y, z]| self.point([x, if mirror { -y } else { y }, z]));
                format!("({})", refs(&pair))
            })
            .collect();
        if mirror {
            rows.reverse();
        }
        let rows = rows.join(",");
        self.entity(format!("B_SPLINE_SURFACE_WITH_KNOTS('',{},1,({rows}),.UNSPECIFIED.,.F.,.F.,.F.,({n},{n}),(2,2),(0.,1.),(0.,1.),.UNSPECIFIED.)", n - 1))
    }
}
