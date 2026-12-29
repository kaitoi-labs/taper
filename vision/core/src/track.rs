//! Sparse correspondences between nearby frames. Integer pixel centers in the upright grid.
//! The caller decides whether the scene and camera justify using any of these matches.
use super::{Result, Size};

type Point = [i32; 2];
const R: i32 = 4;
const SIDE: i32 = 2 * R + 1;

pub struct Tracks {
    pub attempted: usize,
    pub pairs: Vec<(Point, Point)>,
}

struct Level<'a> {
    w: i32,
    h: i32,
    data: std::borrow::Cow<'a, [u8]>,
}

impl Level<'_> {
    fn pixel(&self, x: i32, y: i32) -> i32 {
        self.data[(y * self.w + x) as usize] as i32
    }

    fn contains(&self, [x, y]: Point) -> bool {
        x >= R && x < self.w - R && y >= R && y < self.h - R
    }

    fn half(&self) -> Self {
        let (w, h) = (self.w / 2, self.h / 2);
        let mut data = Vec::with_capacity((w * h) as usize);
        for y in (0..h * 2).step_by(2) {
            for x in (0..w * 2).step_by(2) {
                let sum = self.pixel(x, y)
                    + self.pixel(x + 1, y)
                    + self.pixel(x, y + 1)
                    + self.pixel(x + 1, y + 1);
                data.push(((sum + 2) / 4) as u8);
            }
        }
        Self {
            w,
            h,
            data: data.into(),
        }
    }

    // Determinant / trace penalizes isolated edges and flat patches.
    fn strength(&self, [x, y]: Point) -> i64 {
        let (mut xx, mut yy, mut xy) = (0i64, 0i64, 0i64);
        for v in y - 2..=y + 2 {
            for u in x - 2..=x + 2 {
                let dx = i64::from(self.pixel(u + 1, v) - self.pixel(u - 1, v));
                let dy = i64::from(self.pixel(u, v + 1) - self.pixel(u, v - 1));
                xx += dx * dx;
                yy += dy * dy;
                xy += dx * dy;
            }
        }
        (xx * yy - xy * xy) / (xx + yy + 1)
    }

    fn corners(&self, coarse: &Self, level: usize) -> Vec<Point> {
        let mut cells = [(0, [0, 0]); 48];
        let step = (self.w.max(self.h) / 480).max(1) as usize;
        for y in (R..self.h - R).step_by(step) {
            for x in (R..self.w - R).step_by(step) {
                if !coarse.contains([x >> level, y >> level]) {
                    continue;
                }
                let cell = &mut cells[(8 * x / self.w + 8 * (6 * y / self.h)) as usize];
                let strength = self.strength([x, y]);
                if strength > cell.0 {
                    *cell = (strength, [x, y]);
                }
            }
        }
        // A corner on a cell boundary must not count as two independent matches.
        cells
            .iter()
            .filter_map(|&(score, p)| {
                let stronger =
                    |&(s, q): &(i64, Point)| (s, q) > (score, p) && distance(p, q) < SIDE * SIDE;
                (score >= 800 && !cells.iter().any(stronger)).then_some(p)
            })
            .collect()
    }

    // Zero-mean normalized correlation. All sums for a 9 × 9 patch fit in i32.
    fn correlation(&self, [x, y]: Point, other: &Self, [u, v]: Point) -> f64 {
        let (mut a, mut b, mut aa, mut ab, mut bb) = (0, 0, 0, 0, 0);
        for j in -R..=R {
            for i in -R..=R {
                let p = self.pixel(x + i, y + j);
                let q = other.pixel(u + i, v + j);
                a += p;
                b += q;
                aa += p * p;
                ab += p * q;
                bb += q * q;
            }
        }
        let n = SIDE * SIDE;
        let va = n * aa - a * a;
        let vb = n * bb - b * b;
        if va.min(vb) < n * n * 4 {
            return 0.;
        }
        f64::from(n * ab - a * b) / (f64::from(va) * f64::from(vb)).sqrt()
    }
}

fn pyramid(size: Size, gray: &[u8]) -> Vec<Level<'_>> {
    let mut v = vec![Level {
        w: size.0 as i32,
        h: size.1 as i32,
        data: gray.into(),
    }];
    while v.len() < 3 && v.last().is_some_and(|p| p.w.min(p.h) >= 48) {
        v.push(v.last().unwrap().half());
    }
    v
}

fn distance(a: Point, b: Point) -> i32 {
    (a[0] - b[0]).pow(2) + (a[1] - b[1]).pow(2)
}

fn follow(a: &[Level], b: &[Level], p: Point) -> Option<Point> {
    let mut shift = [0, 0];
    for level in (0..a.len()).rev() {
        let base = p.map(|x| x >> level);
        if !a[level].contains(base) {
            return None;
        }
        let radius = if level == a.len() - 1 { 5 } else { 2 };
        let mut best = (0., base);
        let mut runner_up = 0.0_f64;
        let mut scores = [(0., [0, 0]); 121];
        let mut n = 0;
        for j in -radius..=radius {
            for i in -radius..=radius {
                let next = [base[0] + 2 * shift[0] + i, base[1] + 2 * shift[1] + j];
                if !b[level].contains(next) {
                    continue;
                }
                let score = a[level].correlation(base, &b[level], next);
                scores[n] = (score, next);
                n += 1;
                if score > best.0 {
                    best = (score, next)
                }
            }
        }
        for &(score, q) in &scores[..n] {
            if distance(q, best.1) > 2 {
                runner_up = runner_up.max(score)
            }
        }
        if best.0 < (if level == 0 { 0.9 } else { 0.55 }) || best.0 - runner_up < 0.025 {
            return None;
        }
        shift = [best.1[0] - base[0], best.1[1] - base[1]];
    }
    Some([p[0] + shift[0], p[1] + shift[1]])
}

/// Search at most 64 user points or one corner per cell. Only reciprocal matches survive.
pub fn track(size: Size, first: &[u8], second: &[u8], points: Option<&[Point]>) -> Result<Tracks> {
    let n = size.pixels()? as usize;
    if first.len() != n || second.len() != n {
        return Err("invalid_stride");
    }
    if size.0.min(size.1) < 24 {
        return Err("frames_too_small");
    }
    let a = pyramid(size, first);
    let auto;
    let seeds = if let Some(p) = points {
        if !(1..=64).contains(&p.len())
            || p.iter()
                .enumerate()
                .any(|(i, &q)| !a[0].contains(q) || p[..i].contains(&q))
        {
            return Err("invalid_track_points");
        }
        p
    } else {
        auto = a[0].corners(a.last().unwrap(), a.len() - 1);
        &auto
    };
    let b = pyramid(size, second);
    let mut pairs = Vec::new();
    for &p in seeds {
        if a[0].strength(p) < 800 {
            continue;
        }
        let Some(q) = follow(&a, &b, p) else { continue };
        if b[0].strength(q) >= 800
            && !pairs.iter().any(|&(_, v)| v == q)
            && follow(&b, &a, q).is_some_and(|back| distance(p, back) <= 1)
        {
            pairs.push((p, q))
        }
    }
    Ok(Tracks {
        attempted: seeds.len(),
        pairs,
    })
}
