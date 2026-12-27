//! Fit the path once per span, preserving ellipse arcs or straight section edges.
mod panels;
use super::*;
use crate::sweep::{route::Route, Sweep};

enum Kind<'a> {
    Horizontal,
    Wire(f64, bool),
    Profile(&'a [[f64; 2]], &'a Route, f64),
}

struct Rim {
    vertices: Vec<Id>,
    edges: Ring,
}

// Concatenate exact cubic spans using physical height as the
// parameter. At a smooth join the two handles recover the common
// endpoint after inserting a knot. Keep the full knot otherwise.
fn oval_basis(axes: &mut [Vec<Point>; 3]) -> fit::Basis {
    let z = axes[0][0][2];
    let knots: Vec<_> = axes[0]
        .iter()
        .step_by(3)
        .map(|p| (p[2] - z).abs())
        .collect();
    let mut m = vec![4; knots.len()];
    for i in 1..knots.len() - 1 {
        let t = (knots[i] - knots[i - 1]) / (knots[i + 1] - knots[i - 1]);
        let j = 3 * i;
        let smooth = axes.iter().all(|p| {
            (0..3).all(|a| (p[j - 1][a] + t * (p[j + 1][a] - p[j - 1][a]) - p[j][a]).abs() <= 1e-9)
        });
        m[i] = if smooth { 2 } else { 3 };
    }
    for poles in axes {
        let mut j = 0;
        poles.retain(|_| {
            j += 1;
            j % 3 != 1 || m[(j - 1) / 3] != 2
        });
    }
    (
        3,
        m.iter().map(usize::to_string).collect::<Vec<_>>().join(","),
        knots.into_iter().map(real).collect::<Vec<_>>().join(","),
    )
}

impl Writer {
    pub(crate) fn swept(&mut self, label: &str, s: &Sweep, mirror: f64) -> Result<Id> {
        let levels = s.levels();
        // Reflect the local geometry and reverse its angular parameter
        // together to keep the surface normal outward.
        let at = |z, x: f64, y: f64| {
            let [a, b, c] = s.section_point(z, [mirror * x, y]);
            [mirror * a, b, c]
        };
        self.sections(label, &levels, at, Kind::Horizontal)
    }
    pub(crate) fn tube(
        &mut self,
        label: &str,
        t: &crate::sweep::rail::Tube,
        mirror: f64,
        compact: bool,
    ) -> Result<Id> {
        let levels: Vec<_> = (0..=t.spans()).map(|i| i as f64).collect();
        self.sections(
            label,
            &levels,
            |s, x, y| {
                let [a, b, c] = t.section(s, mirror * x, y);
                [mirror * a, b, c]
            },
            Kind::Wire(t.radius, compact),
        )
    }
    pub(crate) fn route(&mut self, label: &str, r: &Route, mirror: f64) -> Result<Id> {
        if let (Some(q), crate::sweep::route::Source::Sections(rows)) =
            (r.pockets.first(), r.source())
        {
            if let Some(lift) = q.lift {
                // The face of an insert is a translated sub-surface of
                // its parent. Emit just the control net it straddles.
                let degree = if r.is_fair() { 3 } else { 1 };
                let [c, s] = q.right;
                let mut poles = vec![];
                for i in 0..=q.width {
                    let j = (q.edge + if mirror < 0. { q.width - i } else { i }) % rows[0].len();
                    let mut rail = vec![];
                    for a in q.spans.clone() {
                        for k in usize::from(!rail.is_empty())..=degree {
                            let [x, y, z] = r.section_pole(rows, a, j, k);
                            rail.push(self.point([(x + s * lift) * mirror, y - c * lift, z]));
                        }
                    }
                    poles.push(rail);
                }
                let surf =
                    self.rail_sheet(&poles.iter().map(Vec::as_slice).collect::<Vec<_>>(), degree);
                let mut faces = vec![];
                let [rim, _] = self.pocket(r, q, None, mirror, &mut faces)?;
                faces.push(self.face(surf, &[rim], true));
                return Ok(self.loft_solid(label, &faces));
            }
        }
        let levels: Vec<_> = (0..=r.spans()).map(|i| i as f64).collect();
        let mut points = r.corners.clone();
        if mirror < 0. {
            points.reverse();
            for p in &mut points {
                p[0] = -p[0]
            }
        }
        self.sections(
            label,
            &levels,
            |t, x, y| {
                let [a, b, c] = Route::point(r.frame(t), [mirror * x, y]);
                [mirror * a, b, c]
            },
            Kind::Profile(&points, r, mirror),
        )
    }
    pub(super) fn ruled_strip(&mut self, a: &[Id], b: &[Id]) -> Id {
        self.strip(a, b, fit::DEG)
    }
    fn strip(&mut self, a: &[Id], b: &[Id], degree: usize) -> Id {
        self.rail_sheet(&[a, b], degree)
    }
    fn rail_sheet(&mut self, rows: &[&[Id]], degree: usize) -> Id {
        let (degree, mult, k) = fit::knots_for(rows[0].len(), degree);
        let (_, across, u) = fit::knots_for(rows.len(), 1);
        let ids = rows
            .iter()
            .map(|row| format!("({})", refs(row)))
            .collect::<Vec<_>>()
            .join(",");
        self.entity(format!("B_SPLINE_SURFACE_WITH_KNOTS('',1,{degree},({ids}),.UNSPECIFIED.,.F.,.F.,.F.,({across}),({mult}),({u}),({k}),.UNSPECIFIED.)"))
    }
    fn sections(
        &mut self,
        label: &str,
        levels: &[f64],
        at: impl Fn(f64, f64, f64) -> Point,
        kind: Kind<'_>,
    ) -> Result<Id> {
        let (polygon, core) = match kind {
            Kind::Profile(p, route, _) => (p, route.core),
            _ => (&[][..], 0.),
        };
        // A crown is symmetric in X, so mirroring does not change its control net.
        let crown = if let Kind::Profile(_, route, _) = kind {
            route.crown
        } else {
            None
        };
        let arcs = crown.map(|c| [0, 1, 2, 3].map(|i| c.quadrant(i)));
        let ends = arcs.map(|q| q.map(|p| p[0]));
        let oval = polygon.is_empty() && arcs.is_none();
        let corners = if let Some(q) = &ends {
            q
        } else if oval {
            &[[1., 0.], [-1., 0.]][..]
        } else {
            polygon
        };
        let mut direct = None;
        let mut ruled = false;
        let mut fair = false;
        if let Kind::Profile(_, route, sign) = kind {
            use crate::sweep::route::Source;
            fair = route.is_fair();
            ruled = !matches!(route.source(), Source::Guided(_));
            if let Source::Sections(rows) = route.source() {
                direct = Some((route, rows, sign))
            }
        }
        let corner = |level: usize, i: usize, j: usize, fallback: Point| {
            let Some((route, rows, sign)) = direct else {
                return fallback;
            };
            let [x, y, z] = route.section_pole(
                rows,
                level,
                if sign < 0. { corners.len() - 1 - i } else { i },
                j,
            );
            [x * sign, y, z]
        };
        let smooth = direct.filter(|(r, _, _)| r.is_spline());
        let basis = |z| {
            let center = at(z, 0., 0.);
            let axes = [at(z, 1., 0.), at(z, 0., 1.)].map(|p| sub(p, center));
            let normal = if matches!(kind, Kind::Horizontal) {
                Z
            } else {
                unit(cross(axes[0], axes[1]))
            };
            (center, axes, normal)
        };
        let section = |w: &mut Self, z: f64, scale: f64| {
            if let Some((r, _, sign)) = smooth {
                return w.spline_rim(r, sign, z as usize);
            }
            let (center, axes, normal) = basis(z);
            // An ellipse's angular parameter disagrees with the two rational
            // quadrants on the wall. Some readers approximate the missing
            // pcurve by enough to split an otherwise exact rim. Match both
            // parameterizations on fair oval lofts, including circular stations.
            let matched = oval && fair;
            let curve = (oval && !matched).then(|| {
                let [a, b] = axes.map(|v| {
                    scale
                        * match kind {
                            Kind::Wire(r, _) => r,
                            Kind::Horizontal => v[0].hypot(v[1]),
                            Kind::Profile(..) => dot(v, v).sqrt(),
                        }
                });
                let axis = w.axis(center, normal, unit(axes[usize::from(b > a)]));
                if a == b {
                    w.entity(format!("CIRCLE('',#{axis},{})", real(a)))
                } else {
                    w.entity(format!(
                        "ELLIPSE('',#{axis},{},{})",
                        real(a.max(b)),
                        real(a.min(b))
                    ))
                }
            });
            let pts: Vec<_> = corners
                .iter()
                .enumerate()
                .map(|(i, &[x, y])| corner(z as usize, i, 0, at(z, scale * x, scale * y)))
                .collect();
            let vertices: Vec<_> = pts.iter().map(|&p| w.vertex(p)).collect();
            let edges = (0..pts.len())
                .map(|i| {
                    let j = (i + 1) % pts.len();
                    if let Some(q) = &arcs {
                        return w.spline(
                            vertices[i],
                            vertices[j],
                            q[i].iter().map(|&[x, y]| at(z, x, y)).collect(),
                        );
                    }
                    if matched {
                        let s = if i == 0 {scale} else {-scale};
                        let poles = HALF_OVAL.map(|(q,v,_)| w.point(at(z,-s*v,s*q)));
                        let weights = HALF_OVAL.map(|(_,_,w)|real(w)).join(",");
                        let c = w.entity(format!("(BOUNDED_CURVE() B_SPLINE_CURVE(2,({}),.UNSPECIFIED.,.F.,.F.) B_SPLINE_CURVE_WITH_KNOTS((3,2,3),(0.,1.,2.),.UNSPECIFIED.) CURVE() GEOMETRIC_REPRESENTATION_ITEM() RATIONAL_B_SPLINE_CURVE(({weights})) REPRESENTATION_ITEM(''))",refs(&poles)));
                        return w.edge(vertices[i],vertices[j],c);
                    }
                    let c = curve.unwrap_or_else(|| w.line(pts[i], unit(sub(pts[j], pts[i]))));
                    w.edge(vertices[i], vertices[j], c)
                })
                .collect();
            Rim { vertices, edges }
        };
        let rings = |w: &mut Self, z| {
            [1., core]
                .into_iter()
                .filter(|s| *s > 0.)
                .map(|s| section(w, z, s))
                .collect::<Vec<_>>()
        };
        let plane = |w: &mut Self, t| {
            let (p, axes, n) = basis(t);
            w.plane(
                p,
                n,
                if matches!(kind, Kind::Horizontal) {
                    X
                } else {
                    unit(axes[0])
                },
            )
        };
        let cap = |rims: &[Rim], top: bool| {
            rims.iter()
                .enumerate()
                .map(|(i, r)| {
                    if (i == 0) == top {
                        r.edges.clone()
                    } else {
                        reverse(&r.edges)
                    }
                })
                .collect::<Vec<_>>()
        };
        let mut lo = rings(self, 0.);
        let base = plane(self, 0.);
        let mut floor = cap(&lo, false);
        let open = matches!(kind, Kind::Profile(_, r, _) if r.open_foot());
        let mut faces = if open {
            vec![]
        } else {
            vec![self.face(base, &floor, false)]
        };
        let mut sheets = [Vec::new(), Vec::new()];
        let mut resume = 0;
        for (ix, window) in levels.windows(2).enumerate() {
            if ix < resume {
                continue;
            }
            if let Some((r, rows, sign)) = direct.filter(|(r, _, _)| {
                (fair && r.is_spline()) || (self.grouped && (fair || r.pockets.is_empty()))
            }) {
                // Stop on each side of a tool or a flat return. Its original
                // ring is also the boundary of the neighboring grouped patch.
                let mut end = ix;
                // Combine adjacent sampled rows inside each roll. The middle
                // span is the wall. Its shoulders remain separate edges.
                let limit = if r.rolled {
                    let mid = r.spans() / 2;
                    let stop = if ix < mid {
                        mid
                    } else if ix == mid {
                        mid + 1
                    } else {
                        r.spans()
                    };
                    (ix + 2).min(stop)
                } else if self.grouped && fair {
                    levels.len() - 1
                } else {
                    ix + 1
                };
                while end < limit
                    && rows[end][0][2] != rows[end + 1][0][2]
                    && !r.pockets.iter().any(|p| p.spans.contains(&end))
                {
                    end += 1
                }
                if end > ix {
                    let hi = rings(self, levels[end]);
                    faces.extend(self.panels(r, sign, ix..end, &lo[0], &hi[0]));
                    lo = hi;
                    resume = end;
                    continue;
                }
            }
            let (a, b) = (window[0], window[1]);
            // One pair of exact half surfaces per fair oval wall.
            // Split at the horizontal return and leave its rim intact.
            resume = ix + 1;
            if self.grouped
                && fair
                && oval
                && direct.is_none()
                && at(a, 0., 0.)[2] != at(b, 0., 0.)[2]
            {
                while resume + 1 < levels.len()
                    && at(levels[resume], 0., 0.)[2] != at(levels[resume + 1], 0., 0.)[2]
                {
                    resume += 1;
                }
            }
            let hi = rings(self, levels[resume]);
            if matches!(direct,Some((_,rows,_)) if rows[a as usize][0][2]==rows[b as usize][0][2]) {
                let rim = plane(self, a);
                faces.push(self.face(rim, &[lo[0].edges.clone(), reverse(&hi[0].edges)], true));
                lo = hi;
                continue;
            }
            let sample = |i: usize, t: f64| {
                let z = a + (b - a) * t;
                let (x, y) = [(0., 0.), (1., 0.), (0., 1.)][i];
                at(z, x, y)
            };
            // A linear loft span needs only its two endpoint frames.
            let compact = matches!(kind, Kind::Wire(_, true));
            let mut room = 0.;
            let (degree, mut axes) = if fair {
                // Reconstruct the cubic Bezier controls in the oriented
                // section frame. No tolerance or sampling of the preview.
                let cubic = |span: usize, i: usize| {
                    let (a, b) = (levels[span], levels[span + 1]);
                    let (x, y) = [(0., 0.), (1., 0.), (0., 1.)][i];
                    let [p, q, r, s] =
                        [0., 1. / 3., 2. / 3., 1.].map(|t| at(a + (b - a) * t, x, y));
                    let handle = |a: Point, b: Point, c: Point, d: Point| {
                        std::array::from_fn(|j| {
                            (-5. * a[j] + 18. * b[j] - 9. * c[j] + 2. * d[j]) / 6.
                        })
                    };
                    [p, handle(p, q, r, s), handle(s, r, q, p), s]
                };
                (
                    3,
                    std::array::from_fn(|i| {
                        let mut line = cubic(ix, i).to_vec();
                        for span in ix + 1..resume {
                            line.extend_from_slice(&cubic(span, i)[1..]);
                        }
                        line
                    }),
                )
            } else if ruled {
                (
                    1,
                    std::array::from_fn(|i| vec![sample(i, 0.), sample(i, 1.)]),
                )
            } else if compact {
                let (degree, axes, budget) = fit::wire(self.grouped, sample)?;
                if self.grouped {
                    room = budget;
                }
                (degree, axes)
            } else {
                (fit::DEG, controls::<3>(sample)?)
            };
            let basis = if resume > ix + 1 {
                Some(oval_basis(&mut axes))
            } else {
                compact.then(|| fit::wire_basis(&mut axes, degree, room))
            };
            let [origin, u, v] = axes;
            for (side, (start, end)) in lo.iter().zip(&hi).enumerate() {
                let scale = if side == 0 { 1. } else { core };
                let pole = |j: usize, x: f64, y: f64| {
                    std::array::from_fn(|k| {
                        let o = origin[j][k];
                        o + scale * x * (u[j][k] - o) + scale * y * (v[j][k] - o)
                    })
                };
                let mut rows = vec![];
                let mut rails = vec![];
                for (i, &[x, y]) in corners.iter().enumerate() {
                    let points = (0..origin.len())
                        .map(|j| corner(a as usize, i, j, pole(j, x, y)))
                        .collect::<Vec<_>>();
                    if !oval {
                        rows.push(points.iter().map(|&p| self.point(p)).collect::<Vec<_>>())
                    }
                    if let Some(basis) = &basis {
                        let ids = points.iter().map(|&p| self.point(p)).collect::<Vec<_>>();
                        rails.push(self.spline_basis(
                            start.vertices[i],
                            end.vertices[i],
                            &ids,
                            basis,
                        ));
                        rows.push(ids);
                    } else {
                        rails.push(self.spline(start.vertices[i], end.vertices[i], points));
                    }
                }
                for i in 0..corners.len() {
                    let j = (i + 1) % corners.len();
                    if let Some((route, _, sign)) = direct {
                        let id = if sign < 0. { corners.len() - 1 - j } else { i };
                        let found = route
                            .sheets()
                            .into_iter()
                            .enumerate()
                            .find_map(|(s, side)| {
                                let q = side.first()?;
                                let k = q.index(id, corners.len())?;
                                q.spans.contains(&(a as usize)).then_some((s, q, k))
                            });
                        if let Some((s, q, k)) = found {
                            let patches = &mut sheets[s];
                            patches.resize_with(q.width, Patch::default);
                            let index = if sign < 0. { q.width - 1 - k } else { k };
                            patches[index].extend(
                                [&rows[i], &rows[j]],
                                [start.edges[i], rails[j], end.edges[i], rails[i]],
                            );
                            continue;
                        }
                    }
                    let surf = if let Some(q) = &arcs {
                        let middle = [1, 2].map(|k| {
                            let [x, y] = q[i][k];
                            (0..origin.len())
                                .map(|p| self.point(pole(p, x, y)))
                                .collect::<Vec<_>>()
                        });
                        let mult = degree + 1;
                        let ids = [&rows[i], &middle[0], &middle[1], &rows[j]]
                            .map(|row| format!("({})", refs(row)))
                            .join(",");
                        self.entity(format!("B_SPLINE_SURFACE_WITH_KNOTS('',3,{degree},({ids}),.UNSPECIFIED.,.F.,.F.,.F.,(4,4),({mult},{mult}),(0.,1.),(0.,1.),.UNSPECIFIED.)"))
                    } else if oval {
                        let sign = if i == 0 { 1. } else { -1. };
                        let seams = basis
                            .as_ref()
                            .map(|knots| (knots, rows[i].as_slice(), rows[j].as_slice()));
                        self.rational_half(origin.len(), seams, |j, q, v| {
                            pole(j, -sign * v, sign * q)
                        })
                    } else {
                        self.ruled_strip(&rows[i], &rows[j])
                    };
                    let ring = vec![start.edges[i], rails[j], -end.edges[i], -rails[i]];
                    let oriented = if side == 0 { ring } else { reverse(&ring) };
                    faces.push(self.face(surf, &[oriented], side == 0));
                }
            }
            lo = hi;
        }
        if let Some((route, _, sign)) = direct {
            let [front, back] = route.sheets();
            if !front.is_empty() {
                let mut hosts: Vec<_> = sheets
                    .iter()
                    .filter(|p| !p.is_empty())
                    .map(|patches| {
                        let mut poles: Vec<_> =
                            patches.iter().map(|p| p.poles[0].as_slice()).collect();
                        poles.push(&patches.last().unwrap().poles[1]);
                        let surf = self.rail_sheet(&poles, if fair { 3 } else { 1 });
                        (surf, vec![Patch::ring(patches)])
                    })
                    .collect();
                for (i, q) in front.iter().enumerate() {
                    let rings = self.pocket(route, q, back.get(i), sign, &mut faces)?;
                    for ((_, bounds), ring) in hosts.iter_mut().zip(rings) {
                        bounds.push(ring);
                    }
                }
                for (surf, rings) in hosts {
                    faces.push(self.face(surf, &rings, true));
                }
            }
        }
        if open {
            floor.push(lo[0].edges.clone());
            faces.push(self.face(base, &floor, false));
        } else {
            let top = plane(self, *levels.last().unwrap());
            faces.push(self.face(top, &cap(&lo, true), true));
        }
        Ok(self.loft_solid(label, &faces))
    }
    fn loft_solid(&mut self, label: &str, faces: &[Id]) -> Id {
        let shell = self.entity(format!("CLOSED_SHELL('',({}))", refs(faces)));
        self.entity(format!("MANIFOLD_SOLID_BREP('{label}',#{shell})"))
    }
}

// One trimmed face across all intersected spans. Preserve each original
// Bezier knot, share the lateral edge IDs and omit the covered cross-edges.
#[derive(Default)]
struct Patch {
    poles: [Vec<Id>; 2],
    sides: [Ring; 2],
    ends: [Id; 2],
}
impl Patch {
    fn extend(&mut self, rows: [&[Id]; 2], [start, right, end, left]: [Id; 4]) {
        if self.sides[0].is_empty() {
            self.ends[0] = start;
        }
        self.ends[1] = -end;
        self.sides[0].push(right);
        self.sides[1].push(-left);
        for (p, v) in self.poles.iter_mut().zip(rows) {
            p.extend_from_slice(&v[usize::from(!p.is_empty())..]);
        }
    }
    fn ring(patches: &[Self]) -> Ring {
        let mut r: Ring = patches.iter().map(|p| p.ends[0]).collect();
        r.extend(&patches.last().unwrap().sides[0]);
        r.extend(patches.iter().rev().map(|p| p.ends[1]));
        r.extend(patches[0].sides[1].iter().rev());
        r
    }
}
impl Writer {
    fn pocket(
        &mut self,
        r: &Route,
        q: &crate::sweep::route::pocket::Pocket,
        rear: Option<&crate::sweep::route::pocket::Pocket>,
        sign: f64,
        faces: &mut Vec<Id>,
    ) -> Result<[Ring; 2]> {
        let cut = q.lift.is_none();
        let orient = |ring: Ring| if cut { ring } else { reverse(&ring) };
        let count = 2 * q.rows.len();
        let id = |i: usize| if sign < 0. { count - 1 - i } else { i };
        let at = |i, v| {
            let [x, y, z] = q.bend(id(i), v);
            [sign * x, y, z]
        };
        let [c, s] = q.right;
        let inward = [-s * sign, c, 0.];
        let ray = |[x, z]: [f64; 2]| q.ray(r, x, z).map(|[a, b, d]| [sign * a, b, d]);
        let ribs: Vec<_> = (0..count)
            .map(|i| {
                let p = ray(q.xz(id(i)))[0];
                let f = if let Some(exit) = rear {
                    let [x, z] = q.xz(id(i));
                    let [a, b, c] = exit.ray(r, -x, z)[0];
                    [a * sign, b, c]
                } else {
                    at(i, [1., 0.])
                };
                let (a, b) = (self.vertex(p), self.vertex(f));
                let line = self.line(p, inward);
                (a, b, self.edge(a, b, line), f)
            })
            .collect();
        // Each section is a rational quarter ellipse. The middle
        // control is the former sharp corner. Share its end curve
        // between neighboring ruled patches, including seam splits.
        let weights = "(1.,0.7071067811865476,1.)";
        let mut rounds = vec![];
        if q.radius > 0. {
            for (i, &(_, b, _, f)) in ribs.iter().enumerate() {
                let p = at(i, [0., 1.]);
                let e = self.vertex(p);
                let ids = refs(&[f, at(i, [1., 1.]), p].map(|v| self.point(v)));
                let arc=self.entity(format!("(BOUNDED_CURVE() B_SPLINE_CURVE(2,({ids}),.UNSPECIFIED.,.F.,.F.) B_SPLINE_CURVE_WITH_KNOTS((3,3),(0.,1.),.UNSPECIFIED.) CURVE() GEOMETRIC_REPRESENTATION_ITEM() RATIONAL_B_SPLINE_CURVE({weights}) REPRESENTATION_ITEM(''))"));
                rounds.push((p, e, self.edge(b, e, arc), ids));
            }
        }
        let (mut lip, mut floor) = (vec![], vec![]);
        let edge = |writer: &mut Self,
                    q: &crate::sweep::route::pocket::Pocket,
                    lip: &mut Ring,
                    [a, u]: [Id; 2],
                    [p, l]: [f64; 2],
                    [h, t]: [f64; 2]|
         -> Result<()> {
            let point = |x, z| {
                let [a, b, c] = q.ray(r, x, z)[0];
                [sign * a, b, c]
            };
            if l == t {
                // Follow every kink of the isoparametric section. The
                // opposite edge is a single chord in the floor plane.
                let mut points: Vec<_> = q
                    .between(r, p, h, l)
                    .map(|[x, y, z]| [sign * x, y, z])
                    .collect();
                if p > h {
                    points.reverse()
                }
                let (mut prev, mut from) = (a, point(p, l));
                for (to, next) in points
                    .into_iter()
                    .map(|v| (v, None))
                    .chain([(point(h, t), Some(u))])
                {
                    let next = next.unwrap_or_else(|| writer.vertex(to));
                    let line = writer.line(from, unit(sub(to, from)));
                    lip.push(writer.edge(prev, next, line));
                    (prev, from) = (next, to);
                }
            } else {
                let [poles] = controls::<1>(|_, k| point(p + k * (h - p), l + k * (t - l)))?;
                lip.push(writer.spline(a, u, poles));
            }
            Ok(())
        };
        for (i, &(a, b, d, f)) in ribs.iter().enumerate() {
            let j = (i + 1) % ribs.len();
            let (u, v, w, g) = ribs[j];
            let dir = unit(sub(g, f));
            let [p, l] = q.xz(id(i));
            let [h, t] = q.xz(id(j));
            let tail = floor.len();
            if let Some(exit) = rear {
                edge(self, exit, &mut floor, [b, v], [-p, l], [-h, t])?;
            } else {
                let line = self.line(f, dir);
                floor.push(self.edge(b, v, line));
            }
            let start = lip.len();
            edge(self, q, &mut lip, [a, u], [p, l], [h, t])?;
            let side = self.plane(f, unit(cross(dir, inward)), dir);
            let mut ring = lip[start..].to_vec();
            ring.push(w);
            ring.extend(floor[tail..].iter().rev().map(|e| -e));
            ring.push(-d);
            faces.push(self.face(side, &[orient(ring)], cut));
            if !rounds.is_empty() {
                let back = floor[tail];
                let (p, a, d, first) = &rounds[i];
                let (_, b, w, last) = &rounds[j];
                let line = self.line(*p, dir);
                let bottom = self.edge(*a, *b, line);
                let surface=self.entity(format!("(BOUNDED_SURFACE() B_SPLINE_SURFACE(1,2,(({first}),({last})),.UNSPECIFIED.,.F.,.F.,.F.) B_SPLINE_SURFACE_WITH_KNOTS((2,2),(3,3),(0.,1.),(0.,1.),.UNSPECIFIED.) GEOMETRIC_REPRESENTATION_ITEM() RATIONAL_B_SPLINE_SURFACE(({weights},{weights})) REPRESENTATION_ITEM('') SURFACE())"));
                faces.push(self.face(surface, &[vec![back, *w, -bottom, -*d]], true));
                floor[tail] = bottom;
            }
        }
        if rear.is_some() {
            return Ok([reverse(&lip), floor]);
        }
        let surface = self.plane(at(0, [1., 1.]), inward.map(|x| -x), [sign * c, s, 0.]);
        faces.push(self.face(surface, &[orient(floor)], cut));
        Ok([if cut { reverse(&lip) } else { lip }, vec![]])
    }
}

impl Writer {
    // Keep the slope breaks on face boundaries. Spanning multiple kinks
    // in one face makes common fixed-order mass integrators skip them.
    pub(crate) fn grid_sheet(
        &mut self,
        label: &str,
        s: &crate::sweep::sheet::Sheet,
        mirror: f64,
    ) -> Id {
        let mut edges = std::collections::BTreeMap::<(usize, usize), Id>::new();
        let handles: Vec<_> = s
            .points
            .iter()
            .map(|&[x, y, z]| {
                let p = [mirror * x, y, z];
                (self.point(p), self.vertex(p))
            })
            .collect();
        let mut faces = vec![];
        for mut q in s.patches() {
            if mirror < 0. {
                q.swap(1, 3)
            }
            let [a, b, c, d] = q.map(|i| handles[i].0);
            let surface = self.rail_sheet(&[&[a, d], &[b, c]], 1);
            let mut ring = vec![];
            for k in 0..4 {
                let (i, j) = (q[k], q[(k + 1) % 4]);
                if let Some(shared) = edges.remove(&(j, i)) {
                    ring.push(-shared);
                } else {
                    let [(a, u), (b, v)] = [handles[i], handles[j]];
                    let edge = self.spline_ids(u, v, &[a, b], 1);
                    edges.insert((i, j), edge);
                    ring.push(edge);
                }
            }
            faces.push(self.face(surface, &[ring], true));
        }
        debug_assert!(edges.is_empty());
        self.loft_solid(label, &faces)
    }
}
