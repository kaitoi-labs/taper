//! A sampled midsurface with two normal offsets. Adjacent samples span
//! bilinear cells by default, or act as a smooth control net. Both
//! representations are independent of display quality.
use super::*;
mod fair;
pub(crate) mod guides;
mod seat;
mod trim;
pub(crate) use trim::TrimEdge;
type Block<const D: usize> = [[[Point; D]; D]; 2];
use crate::mesh::{cross, dot, sub, MAX_TRIANGLES};

pub(crate) const MAX_WINDOWS: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Grid {
    cols: usize,
    rows: usize,
    closed: bool,
}
impl Grid {
    fn spans(self) -> usize {
        self.cols - usize::from(!self.closed)
    }
    fn size(self) -> usize {
        self.cols * self.rows
    }
    fn at(self, x: usize, y: usize) -> usize {
        y * self.cols + x % self.cols
    }
    fn location(self, k: usize) -> String {
        format!("row {}, column {}", k / self.cols + 1, k % self.cols + 1)
    }
    fn cell(self, x: usize, y: usize) -> [usize; 4] {
        let (a, b) = (self.at(x, y), self.at(x + 1, y));
        [a, b, b + self.cols, a + self.cols]
    }
    // Boundary of the offset grid in outward order. Inner and outer
    // layers share the same samples with the narrow return walls.
    fn patches(self) -> impl Iterator<Item = [usize; 4]> {
        let n = self.size();
        let last = self.rows - 1;
        let rim = move |a, b| [a + n, b + n, b, a];
        let side = move |x, y| self.at(x, y);
        let spans = self.spans();
        let split = if self.closed { spans / 2 } else { spans };
        let bands = [0..split, split..spans].into_iter().flat_map(move |xs| {
            let outer = xs
                .clone()
                .flat_map(move |x| (0..last).map(move |y| self.cell(x, y)));
            let inner = xs.clone().rev().flat_map(move |x| {
                (0..last).map(move |y| {
                    let [a, b, c, d] = self.cell(x, y);
                    [b + n, a + n, d + n, c + n]
                })
            });
            let front = xs.clone().map(move |x| rim(side(x, 0), side(x + 1, 0)));
            let back = xs.rev().map(move |x| rim(side(x + 1, last), side(x, last)));
            outer.chain(inner).chain(front).chain(back)
        });
        let ends = (0..if self.closed { 0 } else { last }).map(move |y| {
            let (a, b) = (side(0, y), side(0, y + 1));
            [a + n, a, b, b + n]
        });
        let right = (0..if self.closed { 0 } else { last }).map(move |y| {
            let (a, b) = (side(spans, y), side(spans, y + 1));
            [a, a + n, b + n, b]
        });
        bands.chain(ends).chain(right)
    }
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Fit {
    Rib {
        host: String,
        rise: Length,
        embed: Length,
    },
    Seat {
        host: String,
        gap: Length,
        samples: [f64; 2],
    },
}
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub(crate) fit: Option<Box<Fit>>,
    pub(crate) span: Option<[u8; 2]>,
    windows: Vec<[u8; 5]>,
    tiles: u8,
    origin: usize,
    split: usize,
    contours: Vec<trim::Contour>,
    fair: bool,
    grid: Grid,
    pub(crate) points: Vec<Point>,
    thickness: f64,
    pub(crate) volume: f64,
}
fn unit(v: Point) -> Option<Point> {
    let n = dot(v, v).sqrt();
    (n >= 1e-10).then(|| v.map(|x| x / n))
}
fn mix(a: Point, b: Point, t: f64) -> Point {
    std::array::from_fn(|j| a[j] + t * (b[j] - a[j]))
}
impl Sheet {
    pub(crate) fn retain_span(mut self, [a, b]: [u8; 2]) -> Result<Self> {
        if a == 0 || a >= b || b as usize > self.grid.rows {
            return Err(format!(
                "span needs two increasing row numbers in 1..={}",
                self.grid.rows
            ));
        }
        self.span = Some([a, b]);
        self.volume = 0.;
        for y in usize::from(a - 1)..usize::from(b - 1) {
            for x in 0..self.grid.spans() {
                self.volume += fair::volume(&self.block(x, y));
            }
        }
        Ok(self)
    }
    /// Evaluate the same front patch used for export. Percentages refer
    /// to the whole parameter grid, independent of adaptive subdivision.
    pub(crate) fn attachment(&self, u: u8, v: u8) -> Result<[Point; 3]> {
        if !self.fair || !self.windows.is_empty() || self.span.is_some() || self.fit.is_some() {
            return Err("patch needs a full fair sheet without openings".into());
        }
        if !(1..100).contains(&u) || !(1..100).contains(&v) {
            return Err("patch coordinates must each be 1 to 99".into());
        }
        let x = f64::from(u) * self.grid.spans() as f64 / 100.;
        let y = f64::from(v) * (self.grid.rows - 1) as f64 / 100.;
        let b = self.block(x as usize, y as usize);
        Ok(fair::evaluate(&b[0], x.fract(), y.fract()))
    }

    pub fn tiles(&self) -> u8 {
        self.tiles
    }
    pub fn opening_count(&self) -> usize {
        self.windows.len() * self.tiles as usize
    }
    /// Template windows in local percentages of one tile.
    pub fn windows(&self) -> &[[u8; 5]] {
        &self.windows
    }
    pub fn window_outline(&self) -> &[[f64; 2]] {
        if self.contours.len() == 1 {
            &self.contours[0].0
        } else {
            &[]
        }
    }
    /// Normalized profiles aligned with windows. Empty entries denote slots.
    pub fn window_outlines(&self) -> impl Iterator<Item = &[[f64; 2]]> {
        (0..self.windows.len()).map(|i| self.contour(i).0.as_slice())
    }
    fn contour(&self, i: usize) -> &trim::Contour {
        &self.contours[i % self.contours.len()]
    }
    pub fn is_fair(&self) -> bool {
        self.fair
    }
    pub fn rows(&self) -> usize {
        self.grid.rows
    }
    pub fn columns(&self) -> usize {
        self.grid.cols
    }
    pub fn closed(&self) -> bool {
        self.grid.closed
    }
    pub fn thickness(&self) -> f64 {
        self.thickness
    }
    pub(crate) fn extent(&self) -> f64 {
        self.points.iter().map(|p| p[0].abs()).fold(0., f64::max)
    }
    pub(crate) fn patches(&self) -> impl Iterator<Item = [usize; 4]> {
        self.grid.patches()
    }
    pub(crate) fn build(
        thickness: Length,
        rows: &[Vec<[Length; 3]>],
        closed: bool,
        fair: bool,
        windows: &[[u8; 5]],
        outlines: &[Vec<[Length; 2]>],
        tiles: u8,
    ) -> Result<Self> {
        thickness.positive("sheet thickness")?;
        let cols = rows.first().map_or(0, Vec::len);
        if !(2..=crate::turn::MAX_POINTS).contains(&rows.len())
            || !(2 + usize::from(closed)..=super::route::MAX_CORNERS).contains(&cols)
            || rows.iter().any(|r| r.len() != cols)
        {
            return Err(
                "sheet needs 2 to 64 matching rows of 2 to 128 XYZ points (at least 3 for closed)"
                    .into(),
            );
        }
        let g = Grid {
            cols,
            rows: rows.len(),
            closed,
        };
        let base: Vec<_> = rows.iter().flatten().map(|p| p.map(Length::mm)).collect();
        let mut normals = vec![[0.; 3]; base.len()];
        for y in 0..g.rows - 1 {
            for x in 0..g.spans() {
                let q = g.cell(x, y);
                for (i, &k) in q.iter().enumerate() {
                    let d = |j: usize| sub(base[q[(i + j) % 4]], base[k]);
                    let a = unit(cross(d(1), d(3))).ok_or_else(|| {
                        let location = g.location(k);
                        for j in [1, 3] {
                            let next = q[(i + j) % 4];
                            if base[next] == base[k] {
                                return format!("sheet repeats the point at {location} and {}. Space the samples apart", g.location(next));
                            }
                        }
                        format!("sheet tangents are collinear at {location}. Move a neighboring sample off the line")
                    })?;
                    normals[k] = sub(normals[k], a.map(|x| -x));
                }
            }
        }
        let thickness = thickness.mm();
        for (k, v) in normals.iter_mut().enumerate() {
            *v = unit(*v)
                .ok_or_else(|| {
                    format!(
                        "sheet normals cancel at {}. Check row direction",
                        g.location(k)
                    )
                })?
                .map(|x| x * thickness * 0.5);
        }
        let points: Vec<_> = [1., -1.]
            .into_iter()
            .flat_map(|sign| {
                base.iter()
                    .zip(&normals)
                    .map(move |(p, v)| std::array::from_fn(|j| p[j] + sign * v[j]))
            })
            .collect();
        if outlines.len() != 1 && (outlines.is_empty() || outlines.len() != windows.len()) {
            return Err("expected a shared outline or one entry per window".into());
        }
        let contours = outlines
            .iter()
            .map(|o| trim::normalize(o))
            .collect::<Result<_>>()?;
        let mut sheet = Self {
            fit: None,
            span: None,
            windows: windows.to_vec(),
            tiles,
            contours,
            origin: 0,
            split: cols / 2,
            grid: g,
            points,
            thickness,
            volume: 0.,
            fair,
        };
        sheet.check_windows()?;
        Self::validated(sheet, base[0])
    }
    /// A sampled strip already has its two normal offsets. Recomputing
    /// normals from its corners would change the fit along a bent trace.
    pub(crate) fn strip(
        cols: usize,
        rows: usize,
        closed: bool,
        plan: &crate::design::Rib,
        points: Vec<Point>,
    ) -> Result<Self> {
        let grid = Grid { cols, rows, closed };
        debug_assert_eq!(points.len(), 2 * grid.size());
        let origin = points[0];
        Self::validated(
            Self {
                fit: Some(Box::new(Fit::Rib {
                    host: plan.host.clone(),
                    rise: plan.rise,
                    embed: plan.embed,
                })),
                span: None,
                windows: vec![],
                tiles: 1,
                contours: vec![],
                origin: 0,
                split: cols / 2,
                grid,
                points,
                thickness: plan.rise.mm() + plan.embed.mm(),
                volume: 0.,
                fair: false,
            },
            origin,
        )
    }
    fn validated(mut sheet: Self, origin: Point) -> Result<Self> {
        let g = sheet.grid;
        if sheet.fair {
            sheet.volume = validate(g, |x, y| sheet.block(x, y), fair::volume)?;
            sheet.volume -= sheet.removed();
            return Ok(sheet);
        }
        let points = &sheet.points;
        validate(
            g,
            |x, y| {
                [0, g.size()].map(|k| {
                    let [a, b, c, d] = g.cell(x, y).map(|i| points[i + k]);
                    [[a, b], [d, c]]
                })
            },
            |_| 0.,
        )?;
        // The exact flux integral over a bilinear cell equals the
        // average of both triangulations. Translate for conditioning.
        let volume = g
            .patches()
            .map(|q| {
                let [a, b, c, d] = q.map(|i| sub(points[i], origin));
                (dot(a, cross(b, c))
                    + dot(a, cross(c, d))
                    + dot(a, cross(b, d))
                    + dot(b, cross(c, d)))
                    / 12.
            })
            .sum();
        if volume <= 0. {
            return Err("sheet has nonpositive volume".into());
        }
        sheet.volume = volume;
        Ok(sheet)
    }
}

// Each partial derivative is a convex combination of parallel control
// differences. A positive mixed product for all triples rules out folds.
fn positive<const D: usize>(p: &Block<D>) -> bool {
    let vectors = |swap: bool| {
        p.iter().flat_map(move |s| {
            (0..D).flat_map(move |i| {
                let at = move |j: usize| if swap { s[j][i] } else { s[i][j] };
                (1..D).map(move |j| sub(at(j), at(j - 1)))
            })
        })
    };
    for u in vectors(false) {
        for v in vectors(true) {
            let n = cross(u, v);
            if p[0]
                .as_flattened()
                .iter()
                .zip(p[1].as_flattened())
                .any(|(&a, &b)| dot(n, sub(a, b)) <= 1e-12)
            {
                return false;
            }
        }
    }
    true
}

// A failed enclosure can mix derivatives from opposite ends of a turn.
// Bisect only uncertain cells, alternating axes for at most two levels each.
// Blending Bernstein controls leaves both the design and the export intact.
fn regular<const D: usize>(p: &Block<D>, depth: u8) -> bool {
    if positive(p) {
        return true;
    }
    if depth == 0 {
        return false;
    }
    let [lo, hi] = bisect(p);
    regular(&lo, depth - 1) && regular(&hi, depth - 1)
}

fn bisect<const D: usize>(p: &Block<D>) -> [Block<D>; 2] {
    let mut lo = *p;
    let mut hi = *p;
    for k in 0..2 {
        for i in 0..D {
            let mut row = p[k][i];
            for step in 0..D {
                lo[k][step][i] = row[0];
                hi[k][D - 1 - step][i] = row[D - 1 - step];
                for j in 0..D - 1 - step {
                    row[j] = mix(row[j], row[j + 1], 0.5);
                }
            }
        }
    }
    // Transposing swaps the tangents. Reverse the offset too to keep orientation.
    lo.swap(0, 1);
    hi.swap(0, 1);
    [lo, hi]
}

// A curved cell's convex hull may cover its neighbor even where the
// surfaces stay apart. Prove separation on smaller hulls, splitting
// each cell at most once in each direction.
fn disjoint<const D: usize>(a: &Block<D>, b: &Block<D>, depth: u8) -> bool {
    separated(a, b) || depth > 0 && bisect(a).iter().all(|half| disjoint(b, half, depth - 1))
}

fn validate<const D: usize>(
    g: Grid,
    block: impl Fn(usize, usize) -> Block<D>,
    measure: impl Fn(&Block<D>) -> f64,
) -> Result<f64> {
    let mut boxes = vec![];
    let mut total = 0.;
    for y in 0..g.rows - 1 {
        for x in 0..g.spans() {
            let p = block(x, y);
            if !regular(&p, 4) {
                return Err(format!(
                    "sheet folds near {}. Align samples or reduce thickness",
                    g.location(g.at(x, y))
                ));
            }
            total += measure(&p);
            let bounds = std::array::from_fn::<_, 3, _>(|j| {
                p.as_flattened()
                    .as_flattened()
                    .iter()
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), q| {
                        (l.min(q[j]), h.max(q[j]))
                    })
            });
            boxes.push((bounds, g.cell(x, y), p));
        }
    }
    // Disjoint convex hulls guarantee disjoint patches. Try inexpensive
    // separators after sweeping boxes. Reject uncertain close approaches.
    // An axis perpendicular to a flat sheet puts every interval on
    // top of every other. Try the other axes before rejecting a dense grid.
    let axis = (0..3)
        .find(|&j| {
            boxes.sort_by(|a, b| a.0[j].0.total_cmp(&b.0[j].0));
            let mut candidates = 0;
            boxes.iter().enumerate().all(|(i, (a, ..))| {
                candidates += boxes[i + 1..].partition_point(|b| b.0[j].0 <= a[j].1);
                candidates <= 2_000_000
            })
        })
        .ok_or("sheet overlap check exceeds budget. Use fewer stations")?;
    for (i, (a, idx, v)) in boxes.iter().enumerate() {
        for (b, other, w) in &boxes[i + 1..] {
            if b[axis].0 > a[axis].1 {
                break;
            }
            if (0..3).any(|j| a[j].1 < b[j].0 || b[j].1 < a[j].0)
                || idx.iter().any(|k| other.contains(k))
            {
                continue;
            }
            if !disjoint(v, w, 4) {
                return Err(format!(
                    "sheet cells at {} and {} may overlap. Increase clearance or reduce thickness",
                    g.location(idx[0]),
                    g.location(other[0])
                ));
            }
        }
    }
    Ok(total)
}
fn separated<const D: usize>(a: &Block<D>, b: &Block<D>) -> bool {
    let separates = |axis: Point| {
        let range = |v: &Block<D>| {
            v.as_flattened()
                .as_flattened()
                .iter()
                .map(|&p| dot(axis, sub(p, a[0][0][0])))
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), t| {
                    (lo.min(t), hi.max(t))
                })
        };
        let (u, v) = range(a);
        let (x, y) = range(b);
        v < x || y < u
    };
    // Test the tangent and side planes at the eight corners of both cells.
    [a, b].into_iter().any(|p| {
        let k = D - 1;
        let p =
            std::array::from_fn::<_, 8, _>(|i| p[i / 4][(i / 2 % 2) * k][((i ^ (i / 2)) % 2) * k]);
        (0..8).any(|i| {
            let edges = [i ^ 1, i ^ 3, i ^ 4].map(|j| sub(p[j], p[i]));
            (0..3).any(|j| separates(cross(edges[j], edges[(j + 1) % 3])))
        })
    })
}

impl Sheet {
    // Refine full parameter intervals, including their two end walls.
    // A neighbor therefore never sees a hanging vertex or a mismatched seam.
    pub(crate) fn mesh(&self, tol: Option<f64>) -> Result<Mesh> {
        let g = self.grid;
        let (mut nx, mut ny) = (vec![1; g.spans()], vec![1; g.rows - 1]);
        let mut blocks = Vec::new();
        let adaptive = tol.is_some();
        let tol = if self.fair {
            let t = tol.unwrap_or(0.1);
            // Preserve parameter samples across every trim and its transition band.
            // Both axes are bounded by the maximum sheet row width.
            let mut free = [[adaptive; super::route::MAX_CORNERS]; 2];
            for index in 0..self.opening_count() {
                let w = self.opening(index);
                for (axis, mask) in free.iter_mut().enumerate() {
                    // Band::new pads at most 15% and snapping may extend
                    // that by one fifth. Leave the whole enclosing span fixed.
                    let pad = 0.2 * (w.hi[axis] - w.lo[axis]);
                    let start = (w.lo[axis] - pad).floor() as usize;
                    let end = ((w.hi[axis] + pad).ceil() as usize).min(mask.len());
                    mask[start..end].fill(false);
                }
            }
            for (y, j) in ny.iter_mut().enumerate() {
                for (x, i) in nx.iter_mut().enumerate() {
                    let block = self.block(x, y);
                    for p in &block {
                        // A return wall needs the original 3/8 bound on its curved axis.
                        let relax = [
                            adaptive && self.span.is_none() && y > 0 && y + 2 < g.rows,
                            adaptive && (g.closed || x > 0 && x + 1 < g.spans()),
                        ];
                        // Trims need fixed UV correspondence along the cut.
                        let [u, v] = fair::steps(p, t, relax, [free[0][x], free[1][y]]);
                        *i = (*i).max(u);
                        *j = (*j).max(v);
                    }
                    blocks.push(block);
                }
            }
            Some(t * 0.25)
        } else {
            tol
        };
        loop {
            let cols = nx.iter().sum::<usize>() + usize::from(!g.closed);
            let rows = ny.iter().sum::<usize>() + 1;
            let fine = Grid {
                cols,
                rows,
                closed: g.closed,
            };
            if fine
                .spans()
                .saturating_mul(rows)
                .saturating_add(usize::from(!g.closed) * (rows - 1))
                > MAX_TRIANGLES / 4
            {
                return Err("sheet exceeds triangle budget. Increase chord tolerance".into());
            }
            let steps = |counts: &[usize], wrap: bool| {
                let mut out = vec![];
                for (i, &n) in counts.iter().enumerate() {
                    out.extend((0..n).map(|k| (i, k as f64 / n as f64)));
                }
                if !wrap {
                    out.push((counts.len() - 1, 1.));
                }
                out
            };
            let (xs, ys) = (steps(&nx, g.closed), steps(&ny, false));
            let mut vertices = Vec::with_capacity(2 * fine.size());
            for layer in [0, g.size()] {
                for &(y, t) in &ys {
                    for &(x, s) in &xs {
                        if self.fair {
                            vertices.push(
                                fair::evaluate(&blocks[y * g.spans() + x][layer / g.size()], s, t)
                                    [0],
                            );
                            continue;
                        }
                        let [a, b, c, d] = g.cell(x, y).map(|i| self.points[layer + i]);
                        vertices.push(mix(mix(a, b, s), mix(d, c, s), t));
                    }
                }
            }
            let mut rx = nx.clone();
            let mut ry = ny.clone();
            let mut faces = vec![];
            // All pieces refine the same parent, including the returns
            // at every possible cut. Even a twisted rim then samples alike.
            let keep = self
                .span
                .map(|r| r.map(|i| ny[..usize::from(i - 1)].iter().sum::<usize>()));
            let cuts = keep.into_iter().flat_map(|_| {
                (1..rows - 1).filter(|&y| ys[y].1 == 0.).flat_map(|y| {
                    (0..fine.spans()).map(move |x| {
                        let a = fine.at(x, y);
                        let b = fine.at(x + 1, y);
                        [a + fine.size(), b + fine.size(), b, a]
                    })
                })
            });
            for mut q in fine.patches().chain(cuts) {
                let pts = q.map(|i| vertices[i]);
                // The return wall is linear through the thickness. Its one
                // cubic direction consumes at most 3/8 of the chord budget,
                // leaving 5/8 for the diagonal instead of the skin's 2/8.
                let wall = self.fair
                    && self.windows.is_empty()
                    && (q[0] < fine.size()) != (q[2] < fine.size());
                let ratio = tol.map_or(0., |t| {
                    super::route::warp(pts) / if wall { t * 2.5 } else { t }
                });
                if ratio > 1. {
                    let i = q[0] % fine.size();
                    let j = q[2] % fine.size();
                    let (a, b) = (i % cols, j % cols);
                    let col = if a.abs_diff(b) > 1 {
                        cols - 1
                    } else {
                        a.min(b)
                    };
                    let row = i.min(j) / cols;
                    let len = |k: usize| {
                        let d = sub(pts[k], pts[0]);
                        dot(d, d)
                    };
                    // Estimate the next count and recheck the resulting subcells.
                    // Bound each pass even when the requested tolerance is tiny.
                    let grow =
                        |n: usize| ((n as f64 * ratio.clamp(1.125, 2.)).ceil() as usize).max(n + 1);
                    if a != b && (i / cols == j / cols || len(1) >= len(3)) {
                        let k = xs[col].0;
                        rx[k] = rx[k].max(grow(nx[k]));
                    } else {
                        let k = ys[row].0;
                        ry[k] = ry[k].max(grow(ny[k]));
                    }
                }
                // Trimming builds its own connectivity from the converged axes.
                if !self.windows.is_empty() {
                    continue;
                }
                // Match the diagonal on both sides of a thin wall, even
                // across an odd wrap. Alternate along the grid to cancel
                // signed volume bias from neighboring saddle patches.
                let inner = q.iter().all(|&i| i >= fine.size());
                let start = q[usize::from(inner)] % fine.size();
                let mut rotate = ((start % cols + start / cols) % 2 == 1) != inner;
                if adaptive && self.fair && !wall {
                    // Avoid the long diagonal of a skew cell. Decide once
                    // in the midplane so both skins retain matching splits.
                    let span = |i: usize| {
                        let middle = |j: usize| {
                            let k = q[j] % fine.size();
                            mix(vertices[k], vertices[k + fine.size()], 0.5)
                        };
                        let d = sub(middle(i), middle(i + 2));
                        dot(d, d)
                    };
                    let (a, b) = (span(0), span(1));
                    if a.min(b) < 0.64 * a.max(b)
                        && [0, fine.size()].into_iter().all(|offset| {
                            let [a, b, c, d] = q.map(|i| vertices[i % fine.size() + offset]);
                            let u = cross(sub(c, b), sub(d, b));
                            let v = cross(sub(d, b), sub(a, b));
                            let ac = cross(sub(b, a), sub(c, a));
                            let ca = cross(sub(c, a), sub(d, a));
                            dot(u, v) > 0. && dot(ac, ca) > 0.
                        })
                    {
                        rotate = b < a;
                    }
                }
                if rotate {
                    q.rotate_left(1);
                }
                if let Some([lo, hi]) = keep {
                    let [a, b] = [q[0], q[2]].map(|i| i % fine.size() / cols);
                    if a.min(b) < lo || a.max(b) > hi || (a == b && a != lo && a != hi) {
                        continue;
                    }
                    // Reverse the shared return without changing its diagonal.
                    if a == b && a == hi && hi + 1 < rows {
                        q.swap(1, 3);
                    }
                    let layer = (hi - lo + 1) * cols;
                    q = q.map(|i| i / fine.size() * layer + i % fine.size() - lo * cols);
                }
                let [a, b, c, d] = q.map(|i| i as u32);
                faces.extend([[a, b, c], [a, c, d]]);
            }
            if rx == nx && ry == ny {
                if !self.windows.is_empty() {
                    let axis =
                        |v: Vec<(usize, f64)>| v.into_iter().map(|(i, s)| i as f64 + s).collect();
                    return self.trim_mesh(&blocks, [axis(xs), axis(ys)], tol.unwrap() * 4.);
                }
                if let Some([lo, hi]) = keep {
                    let mut i = 0;
                    vertices.retain(|_| {
                        let row = i % fine.size() / cols;
                        i += 1;
                        (lo..=hi).contains(&row)
                    });
                }
                return Ok(Mesh { vertices, faces });
            }
            (nx, ny) = (rx, ry);
        }
    }
}

type Net = Vec<Vec<usize>>;
impl Grid {
    fn nets(self, split: usize, limit: usize) -> Vec<Net> {
        let mut faces = vec![];
        let n = self.size();
        let last = self.rows - 1;

        let offset = |v: &[usize]| v.iter().map(|i| i + n).collect::<Vec<_>>();
        let rim = |p| vec![p + n, p];
        let mut lo = 0;
        while lo < self.spans() {
            let hi = if self.closed && lo == 0 {
                split
            } else {
                self.spans()
            };
            let hi = hi.min(lo + limit);
            // Use identical intervals on both skins and their returns.
            // Even a long ribbon has matching edge paths at every seam.
            for a in (0..last).step_by(limit) {
                let b = last.min(a + limit);
                let side = |x| (a..=b).map(|y| self.at(x, y)).collect::<Vec<_>>();
                faces.push((lo..=hi).map(side).collect());
                faces.push((lo..=hi).rev().map(|x| offset(&side(x))).collect());
            }
            faces.push((lo..=hi).map(|x| rim(self.at(x, 0))).collect());
            faces.push((lo..=hi).rev().map(|x| rim(self.at(x, last))).collect());
            lo = hi;
        }
        if !self.closed {
            for a in (0..last).step_by(limit) {
                let side = |x| {
                    (a..=last.min(a + limit))
                        .map(|y| self.at(x, y))
                        .collect::<Vec<_>>()
                };
                let (l, r) = (side(0), side(self.spans()));
                faces.push(vec![offset(&l), l]);
                faces.push(vec![r.clone(), offset(&r)]);
            }
        }
        faces
    }
}
impl Sheet {
    // A degree-one strip can be vastly longer than it is wide. Some
    // readers try to triangulate it as a single high-aspect face. Measure
    // both parametric directions in space before combining its cells.
    pub(crate) fn groupable(&self) -> bool {
        let g = self.grid;
        let mut steps = [0.; 2];
        for y in 0..g.rows - 1 {
            for x in 0..g.spans() {
                let [a, b, _, d] = g.cell(x, y);
                for (i, k) in [b, d].into_iter().enumerate() {
                    let delta = sub(self.points[k], self.points[a]);
                    steps[i] += dot(delta, delta).sqrt();
                }
            }
        }
        let [u, v] = steps;
        u.max(v) <= 6. * u.min(v)
    }

    pub(crate) fn nets(&self, bounded: bool) -> (std::borrow::Cow<'_, [Point]>, Vec<Net>) {
        if self.fair {
            let (p, n) = self.clamped();
            (p.into(), n)
        } else {
            (
                self.points.as_slice().into(),
                self.grid.nets(
                    self.split,
                    // Long, bent strips can lose mass accuracy in CAD readers
                    // that integrate across internal knots, even in grouped mode.
                    if bounded || self.fit.is_some() {
                        2
                    } else {
                        self.grid.cols.max(self.grid.rows)
                    },
                ),
            )
        }
    }
}
