//! A circular opening on an already calibrated plane. The seed describes a dark
//! interior, but only evidence along the projected boundary scores a candidate.
use crate::{
    plane::{distance, Plane, Point},
    Result, Size,
};
use std::f64::consts::TAU;

const N: usize = 48;
const STEP: f64 = 0.4;
#[derive(Clone, Copy, Debug)]
pub struct Rim {
    pub center: Point,
    pub fit_radius_mm: f64,
    pub support: usize,
    pub seed_score: f64,
    pub score: f64,
    pub candidate: Point,
}

fn sample((size, buf): (Size, &[u8]), [x, y]: Point) -> Result<f64> {
    if !(x >= 0. && y >= 0. && x + 1. < size.0 as f64 && y + 1. < size.1 as f64) {
        return Err("patch_outside_frame");
    }
    let stride = size.0 as usize * 4;
    let n = (y as usize) * stride + (x as usize) * 4;
    let read = |k: usize| -> Result<f64> {
        if buf[k + 3] < 128 {
            return Err("transparent_patch");
        }
        Ok((77. * buf[k] as f64 + 150. * buf[k + 1] as f64 + 29. * buf[k + 2] as f64) / 256.)
    };
    let row = |k| -> Result<f64> { Ok((1. - x.fract()) * read(k)? + x.fract() * read(k + 4)?) };
    Ok((1. - y.fract()) * row(n)? + y.fract() * row(n + stride)?)
}

// Local major axis in pixels per millimeter. Keep actual projections
// projective, including skew, foreshortening and position-dependent scale.
fn scale(h: &Plane, [x, y]: Point) -> Result<f64> {
    let eps = h.scale_mm * 1e-5;
    let diff = |a: Point, b: Point| -> Result<Point> {
        let (u, v) = (h.project(a)?, h.project(b)?);
        Ok([(u[0] - v[0]) / (2. * eps), (u[1] - v[1]) / (2. * eps)])
    };
    let [a, b] = diff([x + eps, y], [x - eps, y])?;
    let [c, d] = diff([x, y + eps], [x, y - eps])?;
    let t = a * a + b * b + c * c + d * d;
    let det = (a * d - b * c).abs();
    let s = ((t + (t * t - 4. * det * det).max(0.).sqrt()) * 0.5).sqrt();
    if !s.is_finite() || s <= 0. || det < 0.38 * s * s {
        return Err("foreshortened_rim");
    }
    Ok(s)
}
struct Rays {
    dirs: [Point; N],
    gradient: Vec<f64>,
    len: usize,
}
impl Rays {
    fn scan(image: (Size, &[u8]), h: &Plane, seed: Point, s: f64, r: f64) -> Result<Self> {
        let len = ((r * 1.9 + 2.) / STEP).ceil() as usize;
        let mut gradient = Vec::with_capacity(N * len);
        let dirs = std::array::from_fn(|i| {
            let (sn, cs) = (i as f64 * TAU / N as f64).sin_cos();
            [cs, sn]
        });
        for [u, v] in dirs {
            let read = |t: f64| {
                sample(
                    image,
                    h.project([seed[0] + t * u / s, seed[1] + t * v / s])?,
                )
            };
            for i in 0..len {
                let t = i as f64 * STEP;
                let delta = read(t + 0.95)? - read(t - 0.95)?;
                gradient.push(delta.max(0.) / (delta.max(0.) + 35.))
            }
        }
        Ok(Self {
            dirs,
            gradient,
            len,
        })
    }
    // The wall can have a second, stronger edge inside the opening.
    // Penalize shrinking onto it. A hint never supplies a metric dimension.
    fn score(&self, [x, y, r]: [f64; 3], hint: f64) -> (f64, u64) {
        let mut total = 0.;
        let mut support = 0u64;
        for (d, signal) in self.dirs.iter().zip(self.gradient.chunks_exact(self.len)) {
            support <<= 1;
            // Positive intersection of a ray from the seed with this circle.
            let k = d[0] * x + d[1] * y;
            let t = (k + (r * r - x * x - y * y + k * k).max(0.).sqrt()) / STEP;
            let i = t as usize;
            if i + 1 >= signal.len() {
                continue;
            }
            let g = signal[i] * (1. - t.fract()) + signal[i + 1] * t.fract();
            total += g;
            support |= u64::from(g >= 0.32);
        }
        (total / N as f64 - 0.4 * (1. - r / hint).max(0.), support)
    }
}

/// Only use for an explicitly indicated, visible, circular dark opening.
pub fn locate(image: (Size, &[u8]), h: &Plane, pixel: Point, radius: u32) -> Result<Rim> {
    if !(5..=64).contains(&radius) || image.1.len() != image.0.pixels()? as usize * 4 {
        return Err("invalid_rim");
    }
    let r = radius as f64;
    let (seed, _) = h.measure(pixel)?;
    let s = scale(h, seed)?;
    let rays = Rays::scan(image, h, seed, s, r)?;
    let mut center = [0., 0., r];
    let mut best = (0., 0u64);
    let mut seed_score: f64 = 0.;
    for (width, tick) in [(4, r / 10.), (2, r / 30.), (2, r / 90.), (2, r / 270.)] {
        let [a, b, c] = center;
        for i in -width..=width {
            for j in -width..=width {
                let x = a + tick * i as f64;
                let y = b + tick * j as f64;
                if x * x + y * y > (0.43 * r).powi(2) {
                    continue;
                }
                for k in -width..=width {
                    let v = c + tick * k as f64;
                    if !(0.72 * r..=1.30 * r).contains(&v) {
                        continue;
                    }
                    let next = rays.score([x, y, v], r);
                    if next.0 > best.0 {
                        best = next;
                        center = [x, y, v]
                    }
                }
            }
        }
    }
    // Require three quarters of the rays and no missing quadrant,
    // including gaps across direction zero.
    let support = best.1.count_ones() as usize;
    let gap = (1u64 << (N / 4)) - 1;
    let ring = (best.1 << (N / 4)) | (best.1 >> (N - N / 4));
    if support < 3 * N / 4 || best.0 < 0.38 || (0..N).any(|i| (ring >> i) & gap == 0) {
        return Err("weak_rim");
    }
    for i in 0..=30 {
        seed_score = seed_score.max(rays.score([0., 0., r * (0.72 + i as f64 * 0.019)], r).0);
    }
    let [x, y, v] = center;
    let candidate = h.project([seed[0] + x / s, seed[1] + y / s])?;
    // Ignore subpixel changes and small gains over the concentric fit.
    let center = if best.0 - seed_score > 0.015 && distance(candidate, pixel) > 1. {
        candidate
    } else {
        pixel
    };
    Ok(Rim {
        center,
        fit_radius_mm: v / s,
        support,
        score: best.0,
        seed_score,
        candidate,
    })
}
