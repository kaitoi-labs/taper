//! Prove that the lifted walls and top of a dished part stay apart.
//! A wall is ruled between two levels. When it twists or leans it can pass
//! over the outline above it, where the skin may dip below the wall, and it
//! can meet another wall at a different height.
use super::*;
use crate::mesh::{cross as turn, dot as along_axis, sub as less};

/// Bézier poles of one wall, each with its lower and upper end.
type Wall = Vec<[Point; 2]>;
const ANGLE: f64 = 1e-6;
const DEPTH: u8 = 26;

fn halfway<const N: usize>(a: [f64; N], b: [f64; N]) -> [f64; N] {
    std::array::from_fn(|i| (a[i] + b[i]) / 2.)
}
/// Both halves of a Bézier row.
fn halves<T: Copy>(row: &[T], mid: impl Fn(T, T) -> T) -> [Vec<T>; 2] {
    let mut rest = row.to_vec();
    let (mut a, mut b) = (vec![], vec![]);
    while let (Some(&first), Some(&last)) = (rest.first(), rest.last()) {
        a.push(first);
        b.push(last);
        rest = rest.windows(2).map(|w| mid(w[0], w[1])).collect();
    }
    b.reverse();
    [a, b]
}
fn split(wall: &Wall, across: bool) -> [Wall; 2] {
    if across {
        let half = |keep: usize| {
            let cut = |p: &[Point; 2]| {
                let mut p = *p;
                p[1 - keep] = halfway(p[0], p[1]);
                p
            };
            wall.iter().map(cut).collect()
        };
        return [half(0), half(1)];
    }
    halves(wall, |a, b| [halfway(a[0], b[0]), halfway(a[1], b[1])])
}
fn size(v: Point) -> f64 {
    along_axis(v, v).sqrt()
}
fn total(points: impl Iterator<Item = Point>) -> Point {
    points.fold([0.; 3], |a, p| std::array::from_fn(|i| a[i] + p[i]))
}

/// A plane between two walls that do not touch.
fn separate(a: &Wall, b: &Wall) -> bool {
    let between = |m: Point| {
        let range = |w: &Wall| {
            let all = w.iter().flatten().map(|&p| along_axis(p, m));
            all.fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| {
                (l.min(v), h.max(v))
            })
        };
        let (p, q) = (range(a), range(b));
        let gap = (p.0 - q.1).max(q.0 - p.1);
        gap > EPS * size(m)
    };
    if (0..3).any(|k| between(std::array::from_fn(|i| f64::from(u8::from(i == k))))) {
        return true;
    }
    let center = |w: &Wall| total(w.iter().flatten().copied()).map(|v| v / (2 * w.len()) as f64);
    let gap = less(center(a), center(b));
    // Neighbors in a tight corner part along a plane that leans with them.
    [a, b].into_iter().any(|w| {
        let rise = total(w.iter().map(|p| less(p[1], p[0])));
        let part = along_axis(gap, rise) / along_axis(rise, rise).max(f64::MIN_POSITIVE);
        let run = less(w[w.len() - 1][0], w[0][0]);
        between(std::array::from_fn(|i| gap[i] - part * rise[i])) || between(turn(run, rise))
    })
}
/// A plane through the corner line that two adjacent walls share.
fn hinged(a: &Wall, b: &Wall) -> bool {
    let [low, high] = b[0];
    let line = less(high, low);
    let line = line.map(|v| v / size(line));
    let arms = |w: &Wall| -> Vec<Point> {
        let points = w.iter().flatten().map(|&p| {
            let d = less(p, low);
            let s = along_axis(d, line);
            std::array::from_fn(|i| d[i] - s * line[i])
        });
        // Poles on the line itself lie on every such plane.
        points
            .filter(|&d| size(d) > 1e-9)
            .map(|d| d.map(|v| v / size(d)))
            .collect()
    };
    let (p, q) = (arms(a), arms(b));
    let middle = |arms: &[Point]| {
        let sum = total(arms.iter().copied());
        sum.map(|v| v / size(sum))
    };
    let m = less(middle(&p), middle(&q));
    let m = m.map(|v| v / size(m));
    p.iter().all(|&v| along_axis(v, m) > ANGLE) && q.iter().all(|&v| along_axis(v, m) < -ANGLE)
}
/// How the first of two adjacent walls meets the second on their corner
/// line: along all of it, or with its lower or upper end only.
#[derive(Clone, Copy, PartialEq)]
enum Touch {
    Never,
    Along,
    Low,
    High,
}
// With any touch, `a` ends on the corner line where `b` starts.
fn apart(a: &Wall, b: &Wall, touch: Touch, depth: u8, budget: &mut usize) -> bool {
    use Touch::*;
    if *budget == 0 {
        return false;
    }
    *budget -= 1;
    let done = if touch == Never {
        separate(a, b)
    } else {
        hinged(a, b)
    };
    let across = depth % 2 == 1;
    done || depth > 0 && {
        let (p, q) = (split(a, across), split(b, across));
        (0..4).all(|k| {
            let (i, j) = (k / 2, k % 2);
            let touch = match (touch, i, j) {
                (_, 1, 0) if !across => touch,
                (Along, 0, 0) | (Along, 1, 1) if across => Along,
                (Along, 1, 0) | (Low, 0, 1) if across => Low,
                (Along, 0, 1) | (High, 1, 0) if across => High,
                _ => Never,
            };
            apart(&p[i], &q[j], touch, depth - 1, budget)
        })
    }
}

/// Whether part of a wall, seen from above, lies inside an outline, or with
/// `inside` false beyond it. Its border belongs to neither.
fn reaches(outline: &[V], corners: [V; 4], inside: bool) -> bool {
    let n = outline.len();
    let sides = || (0..n).map(|i| [outline[i], outline[(i + 1) % n]]);
    let far = |p: V| {
        sides().all(|[a, b]| {
            let d = sub(b, a);
            let t = (dot(sub(p, a), d) / dot(d, d)).clamp(0., 1.);
            norm(sub(p, along(a, b, t))) > EPS
        })
    };
    let holds = |p: V| {
        let odd = sides().filter(|[a, b]| {
            (a[1] > p[1]) != (b[1] > p[1])
                && p[0] < a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1])
        });
        odd.count() % 2 == 1
    };
    let pairs = (0..4).flat_map(|i| (i + 1..4).map(move |j| [corners[i], corners[j]]));
    let crosses = |[p, q]: [V; 2]| {
        let run = sub(q, p);
        let mut cuts = vec![0., 1.];
        for [a, b] in sides() {
            let (u, v) = (cross(run, sub(a, p)), cross(run, sub(b, p)));
            if (u > 0.) != (v > 0.) {
                let at = along(a, b, u / (u - v));
                cuts.push(dot(sub(at, p), run) / dot(run, run));
            }
            // An edge along the same line ends without crossing it.
            cuts.push(dot(sub(a, p), run) / dot(run, run));
        }
        cuts.retain(|t| (0. ..=1.).contains(t));
        cuts.sort_by(f64::total_cmp);
        cuts.windows(2).any(|w| {
            let m = along(p, q, (w[0] + w[1]) / 2.);
            far(m) && holds(m) == inside
        })
    };
    if pairs.into_iter().any(crosses) {
        return true;
    }
    // The outline can also lie completely within the wall.
    let p = outline[0];
    inside
        && (0..4).any(|skip| {
            let c: Vec<_> = (0..4).filter(|&i| i != skip).map(|i| corners[i]).collect();
            let s = [0, 1, 2].map(|i| cross(sub(c[(i + 1) % 3], c[i]), sub(p, c[i])));
            s.iter().all(|&v| v > 0.) || s.iter().all(|&v| v < 0.)
        })
}

/// The height between a wall and a level, over the plan of that wall.
#[derive(Clone)]
struct Space {
    /// Rows of Bézier poles along the edge, one per step across the wall.
    height: Vec<Vec<f64>>,
    /// Lower start and end in plan, then the upper ones.
    plan: [V; 4],
}
impl Space {
    fn split(&self, across: bool) -> [Self; 2] {
        let [a, b, c, d] = self.plan;
        let mid = |a: f64, b: f64| (a + b) / 2.;
        if across {
            let n = self.height[0].len();
            let column = |i: usize| self.height.iter().map(|r| r[i]).collect::<Vec<_>>();
            let both: Vec<_> = (0..n).map(|i| halves(&column(i), mid)).collect();
            let half = |k: usize| {
                let row = |j: usize| both.iter().map(|c| c[k][j]).collect();
                (0..self.height.len()).map(row).collect()
            };
            let (e, f) = (halfway(a, c), halfway(b, d));
            return [(half(0), [a, b, e, f]), (half(1), [e, f, c, d])]
                .map(|(height, plan)| Self { height, plan });
        }
        let both: Vec<_> = self.height.iter().map(|r| halves(r, mid)).collect();
        let half = |k: usize| both.iter().map(|r| r[k].clone()).collect();
        let (e, f) = (halfway(a, b), halfway(c, d));
        [(half(0), [a, e, c, f]), (half(1), [e, b, f, d])]
            .map(|(height, plan)| Self { height, plan })
    }
    fn holds(&self, ok: &impl Fn(&Self) -> bool, depth: u8, budget: &mut usize) -> bool {
        if *budget == 0 {
            return false;
        }
        *budget -= 1;
        ok(self)
            || depth > 0
                && self
                    .split(depth % 2 == 1)
                    .iter()
                    .all(|s| s.holds(ok, depth - 1, budget))
    }
    fn open(&self) -> bool {
        self.height.iter().flatten().all(|&h| h > ANGLE)
    }
}

impl Dish {
    fn strip(&self, level: usize, k: usize) -> Wall {
        let high = self.curve(level, k);
        let low = self.curve(level - 1, k);
        let n = high.len() - 1;
        let line = |i: usize| -> Point {
            let t = i as f64 / n as f64;
            std::array::from_fn(|j| low[0][j] + t * (low[1][j] - low[0][j]))
        };
        let foot = |i| if low.len() > n { low[i] } else { line(i) };
        (0..=n).map(|i| [foot(i), high[i]]).collect()
    }
    /// The room between a wall and the skin through its upper level, or its
    /// lower one. Both meet at that end, so the distance to it is taken out.
    fn space(&self, level: usize, k: usize, upper: bool) -> Space {
        let n = self.top.grid[0].len() + self.top.grid.len() - 2;
        let z = self.levels[if upper { level } else { level - 1 }].0;
        let part = |i: usize| i as f64 / n as f64;
        let rows: Vec<Vec<f64>> = (0..=n)
            .map(|j| {
                let gap = |i: usize| {
                    let p = self.wall(level, k, part(j), part(i));
                    let gap = z + self.top.value(xy(p), false) - p[2];
                    if upper {
                        gap
                    } else {
                        -gap
                    }
                };
                poles(&(0..=n).map(gap).collect::<Vec<_>>())
            })
            .collect();
        let columns: Vec<Vec<f64>> = (0..=n)
            .map(|i| poles(&rows.iter().map(|r| r[i]).collect::<Vec<_>>()))
            .collect();
        let row = |j: usize| {
            let (j, left) = if upper { (j, n - j) } else { (j + 1, j + 1) };
            let share = n as f64 / left as f64;
            columns.iter().map(|c| c[j] * share).collect()
        };
        let ends = |l: usize| [0., 1.].map(|t| xy(self.at(l, k, t)));
        let ([a, b], [c, d]) = (ends(level - 1), ends(level));
        Space {
            height: (0..n).map(row).collect(),
            plan: [a, b, c, d],
        }
    }
    /// Each wall stays under the skin through its upper level and over the
    /// one through its lower level, so only walls of one band can still meet.
    pub(super) fn clear(&self) -> bool {
        let mut budget = 400_000;
        let n = self.count();
        for level in self.moving..self.levels.len() {
            let above = &self.levels[level].1;
            let below = &self.levels[level - 1].1;
            for k in 0..n {
                let under = |s: &Space| s.open() || !reaches(above, s.plan, true);
                if !(self.space(level, k, true)).holds(&under, DEPTH, &mut budget) {
                    return false;
                }
                let over = |s: &Space| s.open() && !reaches(below, s.plan, false);
                if self.follows(level - 1)
                    && !(self.space(level, k, false)).holds(&over, DEPTH, &mut budget)
                {
                    return false;
                }
            }
            let walls: Vec<_> = (0..n).map(|k| self.strip(level, k)).collect();
            for (i, a) in walls.iter().enumerate() {
                for (j, b) in walls.iter().enumerate().skip(i + 1) {
                    let last = i == 0 && j + 1 == n;
                    let (a, b) = if last { (b, a) } else { (a, b) };
                    let touch = if last || j == i + 1 {
                        Touch::Along
                    } else {
                        Touch::Never
                    };
                    if !apart(a, b, touch, DEPTH, &mut budget) {
                        return false;
                    }
                }
            }
        }
        true
    }
}
