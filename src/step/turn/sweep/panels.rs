//! Rectangular CAD faces over authored rails. Reuse the exact end edges,
//! including those shared with a pocket, a cap or the next strip.
use super::*;

fn span(n: usize, j: usize, sign: f64) -> usize {
    if sign > 0. {
        j % n
    } else {
        (2 * n - 2 - j % n) % n
    }
}

fn arc(r: &Route, i: usize, j: usize, k: usize, sign: f64) -> [Point; 4] {
    let mut a = r.transverse(i, span(r.corners.len(), j, sign), k);
    if sign > 0. {
        return a;
    }
    a.reverse();
    a.map(|[x, y, z]| [-x, y, z])
}

// Splits affect face selection only. No curve is fitted or flattened.
fn straight(r: &Route, sign: f64, i: usize, j: usize) -> bool {
    let [[x, y, _], b, c, [u, v, _]] = arc(r, i, j, 0, sign);
    let (dx, dy) = (u - x, v - y);
    let eps = 1e-9 * dx.hypot(dy);
    [b, c]
        .iter()
        .all(|p| ((p[0] - x) * dy - (p[1] - y) * dx).abs() <= eps)
}

fn divisions(r: &Route, sign: f64, grouped: bool) -> Vec<usize> {
    let n = r.corners.len();
    // A midpoint knot splits the integration domain symmetrically.
    // Longer runs are poorly integrated by readers that skip knots.
    // Pair shallow turns only, retaining corners and end roll edges.
    if !r.is_fair() {
        let mut cuts = vec![0];
        for j in 1..n {
            if j == cuts[cuts.len() - 1] + 1 {
                // Retain sharp changes on any section, including flared ends.
                if (0..=r.spans()).all(|k| {
                    let p = |i| control(r, sign, k, (i, 3), 0);
                    let a = unit(sub(p(j), p(j - 1)));
                    let b = unit(sub(p(j + 1), p(j)));
                    dot(a, b) > 0.94
                }) {
                    continue;
                }
            }
            cuts.push(j);
        }
        cuts.push(n);
        return cuts;
    }
    if !grouped {
        return (0..=n).collect();
    }
    let mut marks = vec![];
    if r.is_spline() {
        let flat = |j| straight(r, sign, 0, j) && straight(r, sign, r.spans(), j);
        marks.extend((0..n).filter(|&j| flat(j) != flat((j + n - 1) % n)));
    }
    if marks.is_empty() {
        return (0..n).step_by(n.div_ceil(3).min(32)).chain([n]).collect();
    }
    // Wrap at a real change, even when the profile starts halfway through a feature.
    marks.push(n + marks[0]);
    let mut cuts = vec![marks[0]];
    for pair in marks.windows(2) {
        let count = pair[1] - pair[0];
        let chunks = count.div_ceil(32);
        cuts.extend((1..=chunks).map(|k| pair[0] + k * count / chunks));
    }
    cuts
}

// Clamped uniform splines have one copy of every internal knot.
fn uniform(spans: usize, degree: usize) -> (String, String) {
    let (_, m, u) = fit::knots_for(spans + 1, 1);
    (
        if degree == 3 {
            format!("4,{}4", "1,".repeat(spans - 1))
        } else {
            m
        },
        u,
    )
}

// A joined profile can have unequal knot intervals. Share the exact
// parameterization between each face and both of its boundary curves.
fn across(r: &Route, sign: f64, a: usize, b: usize, degree: usize) -> (String, String) {
    let widths = r.spline_widths();
    if widths.is_empty() || b - a == 1 {
        return uniform(b - a, degree);
    }
    let n = widths.len();
    let mut ticks = 0usize;
    let mut at = String::from("0.");
    for j in a..b {
        ticks += usize::from(widths[span(n, j, sign)]);
        at.push_str(&format!(",{ticks}."));
    }
    (format!("4,{}4", "1,".repeat(b - a - 1)), at)
}

// Transverse boundary controls are shared by caps and side faces.
// Index 3 denotes an original control, 0..2 a boundary handle.
fn columns(a: usize, b: usize, cubic: bool) -> impl Iterator<Item = (usize, usize)> {
    std::iter::once((a, if cubic { 0 } else { 3 }))
        .chain(cubic.then_some((a, 1)))
        .chain((a + 1..b).map(|j| (j, 3)))
        .chain(cubic.then_some((b - 1, 2)))
}

fn control(r: &Route, sign: f64, i: usize, (j, h): (usize, usize), k: usize) -> Point {
    let j = j % r.corners.len();
    if h < 3 {
        return arc(r, i, j, k, sign)[h];
    }
    let crate::sweep::route::Source::Sections(rows) = r.source() else {
        unreachable!()
    };
    let [x, y, z] = r.section_pole(
        rows,
        i,
        if sign < 0. {
            r.corners.len() - 1 - j
        } else {
            j
        },
        k,
    );
    [sign * x, y, z]
}

impl Writer {
    fn section(&mut self, r: &Route, sign: f64, level: usize, cuts: &[usize]) -> Rim {
        let pts: Vec<_> = cuts.iter().map(|&j| arc(r, level, j, 0, sign)[0]).collect();
        let mut vertices: Vec<_> = pts[..pts.len() - 1]
            .iter()
            .map(|&p| self.vertex(p))
            .collect();
        vertices.push(if cuts[cuts.len() - 1] - cuts[0] == r.corners.len() {
            vertices[0]
        } else {
            self.vertex(pts[pts.len() - 1])
        });
        let mut edges = vec![];
        for (i, w) in cuts.windows(2).enumerate() {
            let (a, b) = (w[0], w[1]);
            let mut poles: Vec<_> = columns(a, b, true)
                .map(|key| self.point(control(r, sign, level, key, 0)))
                .collect();
            poles.push(self.point(pts[i + 1]));
            let (mult, at) = across(r, sign, a, b, 3);
            let ids = refs(&poles);
            let c=self.entity(format!("B_SPLINE_CURVE_WITH_KNOTS('',3,({ids}),.UNSPECIFIED.,.F.,.F.,({mult}),({at}),.UNSPECIFIED.)"));
            edges.push(self.edge(vertices[i], vertices[i + 1], c));
        }
        Rim { vertices, edges }
    }
    pub(super) fn spline_rim(&mut self, r: &Route, sign: f64, level: usize) -> Rim {
        self.section(r, sign, level, &divisions(r, sign, self.grouped))
    }

    // Bound a local change between two straight sections. The outside
    // and the strips share the same surface and oppositely oriented
    // edges. A strip edge must never continue into an unaffected end.
    fn inset(
        &mut self,
        r: &Route,
        sign: f64,
        surface: Id,
        range: std::ops::Range<usize>,
        faces: &mut Vec<Id>,
    ) -> Option<Ring> {
        let mut first = r.spans();
        let mut last = 0;
        let mut cuts = vec![];
        let mut prev = false;
        for j in range.clone() {
            let mut bent = false;
            for i in 0..=r.spans() {
                if !straight(r, sign, i, j) {
                    first = first.min(i);
                    last = last.max(i);
                    bent = true;
                }
            }
            if bent != prev {
                cuts.push(j)
            }
            prev = bent;
        }
        if prev || cuts.len() < 2 || cuts[0] == range.start || first < 2 || last + 1 >= r.spans() {
            return None;
        }
        let (a, b) = (first - 1, last + 1);
        let lo = self.section(r, sign, a, &cuts);
        let hi = self.section(r, sign, b, &cuts);
        let mult = format!("4,{}4", "3,".repeat(b - a - 1));
        let at = (a..=b)
            .map(|i| real(arc(r, i, cuts[0], 0, sign)[0][2]))
            .collect::<Vec<_>>()
            .join(",");
        let mut sides = vec![];
        for (idx, &j) in cuts.iter().enumerate() {
            let mut poles = vec![];
            for i in a..b {
                for k in 0..3 {
                    poles.push(self.point(arc(r, i, j, k, sign)[0]))
                }
            }
            poles.push(self.point(arc(r, b, j, 0, sign)[0]));
            let ids = refs(&poles);
            let crv=self.entity(format!("B_SPLINE_CURVE_WITH_KNOTS('',3,({ids}),.UNSPECIFIED.,.F.,.F.,({mult}),({at}),.UNSPECIFIED.)"));
            sides.push(self.edge(lo.vertices[idx], hi.vertices[idx], crv));
        }
        for (i, w) in sides.windows(2).enumerate() {
            faces.push(self.face(
                surface,
                &[vec![lo.edges[i], w[1], -hi.edges[i], -w[0]]],
                true,
            ))
        }
        let mut hole = vec![sides[0]];
        hole.extend(hi.edges);
        hole.push(-sides[sides.len() - 1]);
        hole.extend(reverse(&lo.edges));
        Some(hole)
    }

    fn fair_rails(
        &mut self,
        levels: std::ops::Range<usize>,
        rows: &[Vec<Point>],
        count: usize,
        pole: impl Fn(usize, usize, usize) -> Point,
    ) -> (fit::Basis, Vec<Vec<Id>>) {
        let (first, last) = (levels.start, levels.end);
        let xs: Vec<_> = (first..=last)
            .map(|i| (rows[i][0][2] - rows[first][0][2]).abs())
            .collect();
        // Only remove a knot if reinserting it recovers every rail to
        // within one picometre. Preserve the original height intervals.
        let mut m = vec![3; xs.len()];
        m[0] = 4;
        m[last - first] = 4;
        for i in first + 1..last {
            let k = i - first;
            let t = (xs[k] - xs[k - 1]) / (xs[k + 1] - xs[k - 1]);
            if (0..count).all(|j| {
                let (a, b, c) = (pole(i - 1, j, 2), pole(i, j, 1), pole(i, j, 0));
                (0..3).all(|h| (a[h] + t * (b[h] - a[h]) - c[h]).abs() <= 1e-9)
            }) {
                m[k] = 2;
            }
        }
        // At a C2 station the adjacent spans extrapolate to the same
        // pole. A single internal knot lets readers see that continuity.
        let span = |i: usize| xs[i - first + 1] - xs[i - first];
        let extend = |i: usize, j: usize, left: bool| {
            let (k, a, b, t) = if left {
                (i - 1, 2, 1, span(i) / span(i - 1))
            } else {
                (i, 1, 2, span(i - 1) / span(i))
            };
            let (u, v) = (pole(k, j, a), pole(k, j, b));
            std::array::from_fn::<_, 3, _>(|c| u[c] + t * (u[c] - v[c]))
        };
        // A local bend should not force every other station to carry
        // double knots. Test each join against the full control net.
        if self.grouped {
            for i in first + 1..last {
                let q = &mut m[i - first];
                if *q == 2
                    && (0..count).all(|j| {
                        let (a, b) = (extend(i, j, true), extend(i, j, false));
                        (0..3).all(|k| (a[k] - b[k]).abs() <= 1e-9)
                    })
                {
                    *q = 1;
                }
            }
        }
        // An affine height rail needs only its endpoints. Check the
        // Bernstein controls including both handles on every interval.
        let linear = self.grouped
            && (0..count).all(|j| {
                let (a, b) = (pole(first, j, 0), pole(last - 1, j, 3));
                levels.clone().all(|i| {
                    (0..4).all(|k| {
                        let p = pole(i, j, k);
                        let t = (p[2] - a[2]) / (b[2] - a[2]);
                        (0..2).all(|h| (a[h] + t * (b[h] - a[h]) - p[h]).abs() <= 1e-9)
                    })
                })
            });
        let along = if linear {
            (1, "2,2".into(), format!("0.,{}", real(xs[last - first])))
        } else {
            (
                3,
                m.iter().map(usize::to_string).collect::<Vec<_>>().join(","),
                xs.iter().copied().map(real).collect::<Vec<_>>().join(","),
            )
        };
        let rails: Vec<_> = (0..count)
            .map(|j| {
                let mut v = vec![self.point(pole(first, j, 0))];
                if !linear {
                    v.push(self.point(pole(first, j, 1)));
                    for i in first + 1..last {
                        match m[i - first] {
                            1 => v.push(self.point(extend(i, j, span(i - 1) >= span(i)))),
                            k => {
                                v.push(self.point(pole(i - 1, j, 2)));
                                if k == 3 {
                                    v.push(self.point(pole(i - 1, j, 3)))
                                }
                                v.push(self.point(pole(i, j, 1)));
                            }
                        }
                    }
                    v.push(self.point(pole(last - 1, j, 2)));
                }
                v.push(self.point(pole(last - 1, j, 3)));
                v
            })
            .collect();
        (along, rails)
    }

    pub(super) fn panels(
        &mut self,
        r: &Route,
        sign: f64,
        levels: std::ops::Range<usize>,
        lo: &Rim,
        hi: &Rim,
    ) -> Vec<Id> {
        let crate::sweep::route::Source::Sections(rows) = r.source() else {
            unreachable!()
        };
        let degree = if r.is_spline() { 3 } else { 1 };
        let cuts = divisions(r, sign, self.grouped);
        let (first, last) = (levels.start, levels.end);
        let mut cols = vec![];
        let mut starts = vec![];
        for w in cuts.windows(2) {
            starts.push(cols.len());
            cols.extend(columns(w[0], w[1], r.is_spline()));
        }
        let pole = |i, j: usize, k| control(r, sign, i, cols[j], k);
        // Ruled profiles and rolled outlines carry their shape as
        // sections. A linear knot per row preserves every original cell.
        let (along, rails) = if !r.is_fair() {
            let (m, u) = uniform(last - first, 1);
            let rails = (0..cols.len())
                .map(|j| (first..=last).map(|i| self.point(pole(i, j, 0))).collect())
                .collect();
            ((1, m, u), rails)
        } else {
            self.fair_rails(levels, rows, cols.len(), pole)
        };
        let mut edges = Vec::with_capacity(starts.len());
        for (i, &c) in starts.iter().enumerate() {
            let j = if r.is_spline() { i } else { cols[c].0 };
            let ids = refs(&rails[c]);
            let (height, mult, at) = &along;
            let curve=self.entity(format!("B_SPLINE_CURVE_WITH_KNOTS('',{height},({ids}),.UNSPECIFIED.,.F.,.F.,({mult}),({at}),.UNSPECIFIED.)"));
            edges.push(self.edge(lo.vertices[j], hi.vertices[j], curve));
        }
        let mut faces = Vec::with_capacity(edges.len());
        for (i, &start) in starts.iter().enumerate() {
            let a = cols[start].0;
            let b = cuts[i + 1];
            let ids = (start..start + b - a + degree)
                .map(|j| format!("({})", refs(&rails[j % rails.len()])))
                .collect::<Vec<_>>()
                .join(",");
            let (across, u) = across(r, sign, a, b, degree);
            let (a, b) = if r.is_spline() { (i, i + 1) } else { (a, b) };
            let mut path = lo.edges[a..b].to_vec();
            path.push(edges[(i + 1) % edges.len()]);
            path.extend(hi.edges[a..b].iter().rev().map(|e| -e));
            path.push(-edges[i]);
            let surf = self.knot_surface(&ids, &(degree, across, u), &along);
            let mut bounds = vec![path];
            if self.grouped && r.is_spline() {
                bounds.extend(self.inset(r, sign, surf, cuts[i]..cuts[i + 1], &mut faces));
            }
            faces.push(self.face(surf, &bounds, true));
        }
        faces
    }
}

impl Writer {
    pub(in crate::step::turn) fn knot_surface(
        &mut self,
        ids: &str,
        (degree, across, u): &fit::Basis,
        (height, mult, at): &fit::Basis,
    ) -> Id {
        self.entity(format!("B_SPLINE_SURFACE_WITH_KNOTS('',{degree},{height},({ids}),.UNSPECIFIED.,.F.,.F.,.F.,({across}),({mult}),({u}),({at}),.UNSPECIFIED.)"))
    }

    // Clamped surfaces start along the first two control directions.
    // All poles must share that plane to half the last STEP decimal (mm).
    // The basis forms affine combinations, including between knots.
    fn sheet_plane(
        &self,
        [cols, rows]: [usize; 2],
        at: impl Fn(usize, usize) -> Point,
    ) -> Option<[Point; 3]> {
        if !self.grouped {
            return None; // Separate also reproduces archived deliveries.
        }
        let p = at(0, 0);
        let u = sub(at(1, 0), p);
        let v = sub(at(0, 1), p);
        let n = cross(u, v);
        if dot(n, n) <= f64::EPSILON * dot(u, u) * dot(v, v) {
            return None;
        }
        let z = unit(n);
        (0..cols)
            .all(|i| (0..rows).all(|j| dot(sub(at(i, j), p), z).abs() <= 5e-13))
            .then(|| [p, z, unit(u)])
    }

    // Linear knots reproduce the sampled cells. Cubic control sheets
    // share the same face layout but carry their original smooth basis.
    // A wrapped net has two distinct edges between the same endpoints.
    pub(crate) fn group_sheet(
        &mut self,
        label: &str,
        s: &crate::sweep::sheet::Sheet,
        mirror: f64,
        bounded: bool,
    ) -> Id {
        use std::collections::BTreeMap;
        let (net_points, mut nets) = s.nets(bounded);
        let points: Vec<_> = net_points
            .iter()
            .map(|&[x, y, z]| [mirror * x, y, z])
            .collect();
        // Keep the original point order, skipping only interior poles
        // unused by either a boundary curve or a spline support.
        let mut needed = vec![!self.grouped; points.len()];
        let mut planes = Vec::with_capacity(nets.len());
        for net in &mut nets {
            if mirror < 0. {
                net.reverse()
            }
            let (cols, rows) = (net.len(), net[0].len());
            let plane = self.sheet_plane([cols, rows], |i, j| points[net[i][j]]);
            for (i, row) in net.iter().enumerate() {
                for (j, &k) in row.iter().enumerate() {
                    needed[k] |=
                        plane.is_none() || i == 0 || i + 1 == cols || j == 0 || j + 1 == rows;
                }
            }
            planes.push(plane);
        }
        let poles: Vec<_> = points
            .iter()
            .zip(needed)
            .map(|(&p, used)| used.then(|| self.point(p)))
            .collect();
        let pole = |&i: &usize| poles[i].expect("sheet pole");
        let mut vertices = BTreeMap::new();
        let mut edges = BTreeMap::<Vec<usize>, Id>::new();
        let mut faces = vec![];
        let basis = |n: usize| {
            let d = if s.is_fair() && n > 2 { 3 } else { 1 };
            let (mult, at) = uniform(n - d, d);
            (d, mult, at)
        };
        let mut holes = std::collections::BTreeMap::<usize, Vec<Ring>>::new();
        for (side, edges) in s.trims() {
            let [outer, inner] = self.window(&edges, mirror, &mut faces);
            holes.entry(4 * side).or_default().push(outer);
            holes.entry(4 * side + 1).or_default().push(inner);
        }
        for (index, (net, plane)) in nets.into_iter().zip(planes).enumerate() {
            let surface = if let Some([p, z, x]) = plane {
                self.plane(p, z, x)
            } else {
                let ids = net
                    .iter()
                    .map(|row| {
                        let ids = row.iter().map(pole).collect::<Vec<_>>();
                        format!("({})", refs(&ids))
                    })
                    .collect::<Vec<_>>()
                    .join(",");
                self.knot_surface(&ids, &basis(net.len()), &basis(net[0].len()))
            };
            let u = net.len() - 1;
            let v = net[0].len() - 1;
            let mut ring = vec![];
            for path in [
                net.iter().map(|r| r[0]).collect(),
                net[u].clone(),
                net.iter().rev().map(|r| r[v]).collect(),
                net[0].iter().rev().copied().collect(),
            ] {
                let rev: Vec<_> = path.iter().rev().copied().collect();
                if let Some(edge) = edges.remove(&rev) {
                    ring.push(-edge);
                    continue;
                }
                let [a, b] = [path[0], path[path.len() - 1]]
                    .map(|i| *vertices.entry(i).or_insert_with(|| self.vertex(points[i])));
                let ids: Vec<_> = path.iter().map(pole).collect();
                let edge = self.spline_basis(a, b, &ids, &basis(ids.len()));
                edges.insert(path, edge);
                ring.push(edge);
            }
            let mut loops = vec![ring];
            if let Some(cuts) = holes.remove(&index) {
                loops.extend(cuts);
            }
            faces.push(self.face(surface, &loops, true));
        }
        debug_assert!(holes.is_empty() && edges.is_empty());
        self.loft_solid(label, &faces)
    }
}

impl Writer {
    fn window(
        &mut self,
        edges: &[crate::sweep::sheet::TrimEdge],
        mirror: f64,
        faces: &mut Vec<Id>,
    ) -> [Ring; 2] {
        let orient = |[x, y, z]: Point| [x * mirror, y, z];
        let mut rims = [vec![], vec![]];
        let verts: Vec<_> = edges
            .iter()
            .map(|e| {
                let [p, q] = e.contours.each_ref().map(|c| orient(c[0]));
                let (a, b) = (self.vertex(p), self.vertex(q));
                let line = self.line(p, sub(q, p));
                ([a, b], self.edge(a, b, line))
            })
            .collect();
        for (i, e) in edges.iter().enumerate() {
            let j = (i + 1) % edges.len();
            let n = e.knots.len() - 1;
            let d = (e.contours[0].len() - 1) / n;
            let mult = (0..=n)
                .map(|k| (d + usize::from(k == 0 || k == n)).to_string())
                .collect::<Vec<_>>()
                .join(",");
            let knots = e
                .knots
                .iter()
                .map(|&v| real(v))
                .collect::<Vec<_>>()
                .join(",");
            let basis = (d, mult, knots);
            let poles = e.contours.each_ref().map(|row| {
                row.iter()
                    .map(|&p| self.point(orient(p)))
                    .collect::<Vec<_>>()
            });
            for h in 0..2 {
                rims[h].push(self.spline_basis(verts[i].0[h], verts[j].0[h], &poles[h], &basis));
            }
            let wall = if let Some([p, z, x]) =
                self.sheet_plane([poles[0].len(), 2], |i, j| orient(e.contours[j][i]))
            {
                self.plane(p, z, x)
            } else {
                let ids = poles[0]
                    .iter()
                    .zip(&poles[1])
                    .map(|(a, b)| format!("(#{a},#{b})"))
                    .collect::<Vec<_>>()
                    .join(",");
                self.knot_surface(&ids, &basis, &(1, "2,2".into(), "0.,1.".into()))
            };
            let mut ring = vec![rims[0][i], verts[j].1, -rims[1][i], -verts[i].1];
            if mirror < 0. {
                ring = reverse(&ring);
            }
            faces.push(self.face(wall, &[ring], mirror > 0.));
        }
        let layer = usize::from(mirror < 0.);
        rims[layer] = reverse(&rims[layer]);
        rims
    }
}
