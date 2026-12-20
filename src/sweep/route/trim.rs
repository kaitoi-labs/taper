//! Restrict the certified section fan. Each rail is affine in the original
//! rail and moving center. Cutting a span changes its domain, never its fit.
use super::*;
use crate::design::RailCut;
use loft::Cubic;

type Vertex = [f64; 4]; // x, y, center x, center y
fn mix(a: Vertex, b: Vertex, t: f64) -> Vertex {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn contour(mut p: Vec<Vertex>, cut: Option<&RailCut>, stride: usize) -> Result<Vec<Vertex>> {
    let Some(cut) = cut else { return Ok(p) };
    let (rails, low, high, margin) = match *cut {
        RailCut::Pierce { .. }
        | RailCut::Inlay { .. }
        | RailCut::Pocket { .. }
        | RailCut::Pockets { .. } => {
            unreachable!("bounded pockets bypass radial trimming")
        }
        RailCut::Recess { rails, floor } => (rails, floor, 100, 0),
        RailCut::Band {
            rails,
            radii: [a, b],
            margin,
        } => (rails, a, b, margin),
    };
    let n = p.len() / stride;
    if rails[0] == rails[1] || rails.iter().any(|&v| v == 0 || v as usize > n) {
        return Err(format!("choose two distinct profile rails from 1 to {n}"));
    }
    if low == 0 || low >= high || high > 150 || margin > 49 {
        return Err(
            "use increasing radii in 1..150 (recess floor below 100) and side margin in 0..49"
                .into(),
        );
    }
    let [a, b] = rails.map(|v| v as usize - 1);
    let end = ((b + n - a) % n) * stride;
    p.rotate_left(a * stride);
    p.push(p[0]);
    let scale = |&q: &Vertex, r: u8| mix([q[2], q[3], q[2], q[3]], q, r as f64 / 100.);
    // The two sides at each end stay on a ray. The certified positive
    // sectors of the parent cannot cross under this restriction.
    if matches!(cut, RailCut::Recess { .. }) {
        return Ok(p[..=end]
            .iter()
            .map(|v| scale(v, low))
            .chain(p[end..].iter().copied())
            .collect());
    }
    let step = margin as f64 * stride as f64 / 100.;
    let k = step.floor() as usize;
    let at = |i, j| mix(p[i], p[j], step.fract());
    let (left, right) = (at(k, k + 1), at(end - k, end - k - 1));
    let arc = &mut p[k..=end - k];
    arc[0] = left;
    arc[end - 2 * k] = right;
    Ok(arc
        .iter()
        .map(|v| scale(v, high))
        .chain(arc.iter().rev().map(|v| scale(v, low)))
        .collect())
}

pub(super) fn apply(
    parent: &Route,
    slice: Option<[Length; 2]>,
    cut: Option<&RailCut>,
    stride: usize,
) -> Result<Route> {
    let Source::Sections(rows) = &parent.source else {
        unreachable!()
    };
    let z = |i: usize| rows[i][0][2];
    let bounds = [z(0), z(parent.spans())];
    let [lo, hi] = slice.map_or(bounds, |s| s.map(Length::mm));
    if lo < bounds[0] || hi > bounds[1] || hi - lo < 0.001 - 1e-10 {
        return Err(format!(
            "slice needs rising planes at least 1 um apart within {}..{} mm",
            bounds[0], bounds[1]
        ));
    }
    let mut grid = cut
        .filter(|c| !matches!(c, RailCut::Band { margin: 1.., .. }))
        .map(|c| {
            Box::new(Grid {
                spans: vec![],
                band: matches!(c, RailCut::Band { .. }),
            })
        });
    let mut rings = Vec::new();
    let mut tracks = Vec::<Vec<Cubic>>::new();
    for i in 0..parent.spans() {
        let (bottom, top) = (lo.max(z(i)), hi.min(z(i + 1)));
        if top <= bottom {
            continue;
        }
        let t = |h| (h - z(i)) / (z(i + 1) - z(i));
        let (a, b) = (t(bottom), t(top));
        let rails = |u, offset: f64| {
            (0..rows[0].len())
                .map(|j| {
                    if parent.is_fair() {
                        let c = &parent.curves[j * parent.spans() + i];
                        let v = c.at(u);
                        let d = c.derivative(u);
                        std::array::from_fn(|k| v[k] + offset * d[k])
                    } else {
                        let coord = |q: usize| {
                            [
                                rows[q][j][0],
                                rows[q][j][1],
                                parent.centers[q][0],
                                parent.centers[q][1],
                            ]
                        };
                        mix(coord(i), coord(i + 1), u + offset)
                    }
                })
                .collect::<Vec<_>>()
        };
        let d = (b - a) / 3.;
        let [start, p, q, end] = [rails(a, 0.), rails(a, d), rails(b, -d), rails(b, 0.)];
        let start0 = contour(start.clone(), cut, stride)?;
        if let (Some(g), Some(c)) = (&mut grid, cut) {
            g.spans.push(bounds_for([&start, &p, &q, &end], c, stride));
        }
        let start = start0;
        let end = contour(end, cut, stride)?;
        let ring = |v: &[Vertex], h| v.iter().map(|p| [p[0], p[1], h]).collect::<Vec<_>>();
        if rings.is_empty() {
            rings.push(ring(&start, bottom));
        }
        rings.push(ring(&end, top));
        if parent.is_fair() {
            let (p, q) = (contour(p, cut, stride)?, contour(q, cut, stride)?);
            tracks.resize_with(start.len(), Vec::new);
            for (j, track) in tracks.iter_mut().enumerate() {
                let mut c = parent.curves[i].clone();
                c.0 = [start[j], p[j], q[j], end[j]];
                track.push(c);
            }
        }
    }
    let mut result = sections::assemble(
        rings,
        parent.is_fair(),
        false,
        Some(tracks.into_iter().flatten().collect()),
    )?;
    result.grid = grid;
    Ok(result)
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Grid {
    pub(super) spans: Vec<Pair>,
    pub(super) band: bool,
}

// A seat and its insert see the same parent even though each owns only
// part of it. Store two scalars per span, never another copy of the loft.
// Bernstein differences bound longitudinal acceleration and the first
// derivative of each transverse edge, including the two radial returns.
fn bounds_for(p: [&[Vertex]; 4], cut: &RailCut, stride: usize) -> Pair {
    let (ends, lo, hi) = match *cut {
        RailCut::Pierce { .. }
        | RailCut::Inlay { .. }
        | RailCut::Pocket { .. }
        | RailCut::Pockets { .. } => {
            unreachable!("bounded pockets bypass radial trimming")
        }
        RailCut::Recess { rails, floor } => (rails, floor, 100),
        RailCut::Band { rails, radii, .. } => (rails, radii[0], radii[1].max(100)),
    };
    let mut twist = 0_f64;
    let mut bend = 0_f64;
    let n = p[0].len();
    let scale = f64::from(hi) / 100.;
    for j in 0..n {
        let path = p.map(|pole| pole[j]);
        for t in path.windows(3) {
            let [x, y, c, d]: Vertex = std::array::from_fn(|i| t[0][i] - 2. * t[1][i] + t[2][i]);
            let at = |s: f64| (c + (x - c) * s).hypot(d + (y - d) * s);
            bend = bend.max(at(scale)).max(at(f64::from(lo) / 100.));
        }
        let edge = p.map(|pole| {
            let [x, y, ..] = pole[j];
            let [u, v, ..] = pole[(j + 1) % n];
            [x - u, y - v]
        });
        twist = twist.max(scale * across(edge));
        if ends.iter().any(|&i| (i as usize - 1) * stride == j) {
            let radial = path.map(|[x, y, c, d]| [x - c, y - d]);
            twist = twist.max(across(radial) * f64::from(hi - lo) / 100.);
        }
    }
    [0.75 * twist, 0.75 * bend]
}

// If every control vector is acute to every other, the projection stays
// on the edge. The perpendicular contribution peaks on the limiting rays
// unless the derivative changes projection sign inside the cone.
fn across(p: [Pair; 4]) -> f64 {
    let dot = |a: Pair, b: Pair| a[0] * b[0] + a[1] * b[1];
    let acute = p.iter().all(|&a| p.iter().all(|&b| dot(a, b) > 0.));
    let [a, b, c] = [0, 1, 2].map(|i| {
        let v = [p[i + 1][0] - p[i][0], p[i + 1][1] - p[i][1]];
        if acute && p.iter().all(|&a| dot(a, v) * dot(p[0], v) > 0.) {
            p.iter()
                .map(|&a| det(a, v).abs() / a[0].hypot(a[1]))
                .fold(0., f64::max)
        } else {
            v[0].hypot(v[1])
        }
    });
    // Each derivative is a weighted sum of the three differences.
    // Take the actual peak of that quadratic bound on [0,1].
    if b > a.max(c) {
        a + (b - a) * (b - a) / ((b - a) + (b - c))
    } else {
        a.max(c)
    }
}
