//! Uniform bicubic control nets. Split at every knot for checking and
//! sampling. Clamp only the four sides of each CAD face for export.
use super::*;
use std::array::from_fn;

#[derive(Clone, Copy)]
enum Pole {
    Knot(usize),
    Handle(usize, usize),
    Control(usize),
}
use Pole::*;

impl Pole {
    fn at(self, n: usize, wrap: bool, p: impl Fn(usize) -> Point) -> Point {
        match self {
            Control(i) => p(i),
            Handle(i, j) => mix(p(i % n), p(j % n), 1. / 3.),
            // Extrapolating a single ghost control continues an open
            // end linearly. The first and last points stay on the rim.
            Knot(i) if !wrap && (i == 0 || i + 1 == n) => p(i),
            Knot(i) => mix(
                p(i % n),
                mix(p((i + n - 1) % n), p((i + 1) % n), 0.5),
                1. / 3.,
            ),
        }
    }
}
fn span(i: usize) -> [Pole; 4] {
    [Knot(i), Handle(i, i + 1), Handle(i + 1, i), Knot(i + 1)]
}

impl Sheet {
    fn pole(&self, layer: usize, x: Pole, y: Pole) -> Point {
        let g = self.grid;
        y.at(g.rows, false, |j| {
            x.at(g.cols, g.closed, |i| {
                self.points[layer * g.size() + g.at(i, j)]
            })
        })
    }
    pub(super) fn block(&self, x: usize, y: usize) -> Block<4> {
        from_fn(|layer| span(y).map(|v| span(x).map(|u| self.pole(layer, u, v))))
    }

    pub(super) fn clamped(&self) -> (Vec<Point>, Vec<Net>) {
        let line = |lo, hi| {
            [Knot(lo), Handle(lo, lo + 1)]
                .into_iter()
                .chain((lo + 1..hi).map(Control))
                .chain([Handle(hi, hi - 1), Knot(hi)])
        };
        let g = self.grid;
        let mut xs: Vec<_> = line(0, g.spans()).collect();
        if g.closed {
            let mid = self.split;
            xs = line(0, mid)
                .take(mid + 2)
                .chain(line(mid, g.cols).take(g.cols - mid + 2))
                .collect();
        }
        // Clamp at the original knots. Using a shorter source net here
        // would extrapolate its end rows and change both tangent handles.
        let [a, b] = self
            .span
            .map_or([0, g.rows - 1], |r| r.map(|i| usize::from(i) - 1));
        let net = Grid {
            cols: xs.len(),
            rows: b - a + 3,
            ..g
        };
        let mut points = Vec::with_capacity(2 * net.size());
        for k in 0..2 {
            for y in line(a, b) {
                points.extend(xs.iter().map(|&x| self.pole(k, x, y)));
            }
        }
        (points, net.nets(self.split + 2, net.cols.max(net.rows)))
    }
}

type Patch = [[Point; 4]; 4];
fn curve(p: [Point; 4], t: f64) -> [Point; 2] {
    let [a, b, c] = [0, 1, 2].map(|i| mix(p[i], p[i + 1], t));
    let (l, r) = (mix(a, b, t), mix(b, c, t));
    [mix(l, r, t), sub(r, l).map(|x| 3. * x)]
}
pub(super) fn evaluate(p: &Patch, u: f64, v: f64) -> [Point; 3] {
    let rows = p.map(|r| curve(r, u));
    let [a, dv] = curve(rows.map(|r| r[0]), v);
    [a, curve(rows.map(|r| r[1]), v)[0], dv]
}
// The solid is linear through the gauge. Integrate its quadratic
// Jacobian in depth exactly. The remaining bidegree is at most (8,8).
pub(super) fn volume(block: &Block<4>) -> f64 {
    use crate::turn::integrate;
    integrate(0., 1., |u| integrate(0., 1., |v| density(block, u, v)))
}

pub(super) fn density(block: &Block<4>, u: f64, v: f64) -> f64 {
    let [p, a, b] = evaluate(&block[0], u, v);
    let [q, c, d] = evaluate(&block[1], u, v);
    let w = sub(p, q);
    let jac = |x, y| dot(cross(x, y), w);
    (2. * (jac(a, b) + jac(c, d)) + jac(a, d) + jac(c, b)) / 6.
}

// Use 3/8 of the tolerance per axis, leaving a quarter for triangulation.
// For a cubic with second differences a,b, the deviation from a chord
// of width h on a centered interval is
// h² (u² - 1/4) (3 d + u h (b-a)), d the midpoint second difference.
// |u (u² - 1/4)| <= sqrt(3)/36. Convexity puts the worst midpoint
// on the first or last interval. Other rows blend these same bounds.
pub(super) fn steps(p: &Patch, t: f64, relax: [bool; 2], geometric: [bool; 2]) -> [usize; 2] {
    let mut bound = [0_f64; 2];
    let mut counts = [1; 2];
    for (axis, transpose) in [false, true].into_iter().enumerate() {
        let norm = |v| dot(v, v).sqrt();
        let mut steps = 1;
        for i in 0..4 {
            let q = |j: usize| if transpose { p[j][i] } else { p[i][j] };
            let [a, b] = [0, 1].map(|j| sub(sub(q(j), q(j + 1)), sub(q(j + 1), q(j + 2))));
            let (x, y) = if norm(a) > norm(b) { (a, b) } else { (b, a) };
            bound[axis] = bound[axis].max(2. * norm(x));
            let n = (2. * norm(x) / t)
                .sqrt()
                .ceil()
                .clamp(1., MAX_TRIANGLES as f64) as usize;
            if n > steps {
                let h = 1. / (n - 1) as f64;
                let bound = 2. * norm(mix(x, y, h * 0.5)) + 0.129 * h * norm(sub(a, b));
                steps = if h * h * bound <= t { n - 1 } else { n };
            }
        }
        counts[axis] = steps;
    }
    // A nearly ruled patch needs little of its allowance along the
    // straight direction. Transfer only the provably unused portion,
    // retaining the full triangulation reserve and the original knots.
    for i in 0..2 {
        if relax[i] && counts[1 - i] == 1 && bound[1 - i] < t && counts[i] > 1 {
            let n = (bound[i] / (2. * t - bound[1 - i])).sqrt().ceil() as usize;
            // Do not coarsen the long direction of a narrow cell near a pole.
            let [a, b, c, d] = [p[0][0], p[0][3], p[3][3], p[3][0]];
            let sides = [sub(a, b), sub(b, c), sub(c, d), sub(d, a)].map(|v| dot(v, v));
            let (long, short) = (sides[i].max(sides[i + 2]), sides[1 - i].min(sides[3 - i]));
            if long <= short * (8. * n as f64).powi(2) {
                counts[i] = counts[i].min(n.max(1));
            }
        }
    }
    // Check every count we skip. Neighbors can still request an
    // intermediate count on a shared edge. Cap work on very fine grids.
    if geometric[0] || geometric[1] {
        for i in 0..2 {
            if !geometric[i] || !(2..=12).contains(&counts[i]) {
                continue;
            }
            let rows = if i == 0 {
                *p
            } else {
                std::array::from_fn(|a| std::array::from_fn(|b| p[b][a]))
            };
            let squared = |a, b| {
                let d = sub(a, b);
                dot(d, d)
            };
            let [a, b, c, d] = [rows[0][0], rows[0][3], rows[3][3], rows[3][0]];
            let long = squared(a, b).max(squared(c, d));
            let short = squared(a, d).min(squared(b, c));
            while counts[i] > 1 {
                let n = counts[i] - 1;
                if long * (counts[1 - i] as f64).powi(2) > short * (3. * n as f64).powi(2)
                    || !along_chords(&rows, n, t)
                {
                    break;
                }
                counts[i] = n;
            }
        }
    }
    counts
}

// A cubic can accelerate along the chord without bending. Use one
// monotone chord parameter for all four rows. The two interior Bernstein
// weights sum to at most 3/4, so a t/2 residual at the handles costs at
// most 3t/8 even after blending the rows. Endpoints remain unchanged.
fn along_chords(rows: &Patch, n: usize, t: f64) -> bool {
    let h = 1. / n as f64;
    let mut left = rows.map(|r| curve(r, 0.));
    for j in 1..=n {
        let right = rows.map(|r| curve(r, j as f64 * h));
        let chords = [0, 1, 2, 3].map(|i| sub(right[i][0], left[i][0]));
        let size = chords.iter().map(|&v| dot(v, v)).sum::<f64>();
        if size <= 1e-14 {
            return false;
        }
        let mut sum = 0.;
        for handles in [left, right] {
            let offsets = handles.map(|q| q[1].map(|x| x * h / 3.));
            let fraction = (0..4).map(|i| dot(offsets[i], chords[i])).sum::<f64>() / size;
            sum += fraction;
            if fraction < 0.
                || sum > 1.
                || (0..4).any(|i| {
                    let e = sub(offsets[i], chords[i].map(|v| v * fraction));
                    dot(e, e) > 0.25 * t * t
                })
            {
                return false;
            }
        }
        left = right;
    }
    true
}
