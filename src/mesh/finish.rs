//! Bounded, periodic material fields. Every viewer samples the same local tile.
//! Values are color in sRGB, roughness multiplier and tangent-space normal.
use crate::design::{Color, Motif, Point, Recipe};
use std::f64::consts::TAU;

#[derive(Default, Clone, Copy)]
pub(crate) struct Texel {
    pub color: Color,
    pub rough: u8,
    pub metal: u8,
    pub emission: Color,
    pub normal: Color,
}
pub(crate) struct Tile {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<Texel>,
}

// Wrap lattice coordinates before hashing. Warping a periodic field by a
// periodic displacement leaves both sides of each seam continuous.
pub(crate) fn lattice(seed: u16, i: i32, j: i32, a: i32, b: i32) -> f64 {
    let mut h = (i.rem_euclid(a) as u32).wrapping_mul(0x9e3779b1)
        ^ (j.rem_euclid(b) as u32).wrapping_mul(0x85ebca77)
        ^ u32::from(seed);
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb352d);
    h = (h ^ (h >> 15)).wrapping_mul(0x846ca68b);
    f64::from(h ^ (h >> 16)) / 2147483648. - 1.
}
pub(crate) fn noise(seed: u16, u: f64, v: f64, a: i32, b: i32) -> f64 {
    let x = u * f64::from(a);
    let y = v * f64::from(b);
    let hash = |i, j| lattice(seed, i, j, a, b);
    let blend = |a: f64, b: f64, t: f64| a + (b - a) * t * t * (3. - 2. * t);
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    let row = |j| blend(hash(i, j), hash(i + 1, j), x - x.floor());
    blend(row(j), row(j + 1), y - y.floor())
}

pub(crate) const PREVIEW_SIDE: usize = 256;

impl Tile {
    // Object charts have lower texel density than repeating tiles. Match the
    // linear filtering used by viewers and keep the original preset path intact.
    pub fn smooth_sample(&self, [u, v]: [f64; 2]) -> Texel {
        let axis = |x: f64, n: usize| {
            let p = x.rem_euclid(1.) * n as f64 - 0.5;
            let a = (p.floor() as isize).rem_euclid(n as isize) as usize;
            (a, (a + 1) % n, p - p.floor())
        };
        let (x, x1, s) = axis(u, self.width);
        let (y, y1, t) = axis(v, self.height);
        let at = |x, y| self.pixels[y * self.width + x];
        let [a, b, c, d] = [at(x, y), at(x1, y), at(x, y1), at(x1, y1)];
        let blend = |a: u8, b: u8, c: u8, d: u8| {
            let row = |lo, hi| f64::from(lo) * (1. - s) + f64::from(hi) * s;
            (row(a, b) * (1. - t) + row(c, d) * t).round() as u8
        };
        let rgb = |f: fn(Texel) -> Color| {
            std::array::from_fn(|k| blend(f(a)[k], f(b)[k], f(c)[k], f(d)[k]))
        };
        Texel {
            color: rgb(|p| p.color),
            rough: blend(a.rough, b.rough, c.rough, d.rough),
            metal: blend(a.metal, b.metal, c.metal, d.metal),
            normal: rgb(|p| p.normal),
            emission: rgb(|p| p.emission),
        }
    }
    pub fn sample(&self, [u, v]: [f64; 2]) -> Texel {
        let at = |t: f64, n: usize| ((t.rem_euclid(1.) * n as f64) as usize).min(n - 1);
        self.pixels[at(v, self.height) * self.width + at(u, self.width)]
    }
}

impl Recipe {
    fn field(self, u: f64, v: f64) -> crate::material::Sample {
        let cloud = noise(self.seed, u, v, 5, 7);
        let fleck = noise(self.seed.wrapping_add(11), u, v, 113, 69);
        let grit = fleck * f64::from(self.scatter) / 100.;
        let worn = f64::from(self.wear) / 100. * (cloud * 0.8 + 0.34 + grit * 0.21).clamp(0., 1.);
        let (tone, height, rough) = match self.motif {
            Motif::Field(_) | Motif::Object(_) => unreachable!("fields use a compiled program"),
            Motif::Wood => {
                let y = v
                    + 0.067 * cloud
                    + 0.055 * (TAU * (u + v)).sin()
                    + 0.019 * (TAU * (3. * u - v)).sin();
                let rings = noise(self.seed, u, y, 7, 19);
                let lines = noise(self.seed, u, y, 25, 103);
                let streaks = noise(self.seed, u, y, 12, 45);
                let t = 0.37
                    + 0.31 * rings
                    + 0.15 * streaks
                    + 0.075 * lines
                    + 0.094 * grit
                    + 0.44 * worn;
                (
                    t,
                    0.23 * rings + 0.11 * lines + 0.15 * streaks + 0.14 * grit,
                    0.48 + 0.14 * lines + 0.14 * worn + 0.12 * grit,
                )
            }
            Motif::Stamp => {
                let x = (u - 0.5).abs();
                let y = (v - 0.5).abs();
                let bars = (x - 0.272).max(y.min((y - 0.196).abs()) - 0.018);
                let sides = ((x - 0.255).abs() - 0.013).max(y - 0.232);
                let pit = (0.5 - 32. * bars.min(sides)).clamp(0., 1.) * (1. - worn);
                (
                    0.95 - 0.19 * pit + 0.06 * grit,
                    -pit + 0.05 * grit,
                    0.44 + 0.36 * pit + 0.12 * grit,
                )
            }
            Motif::Noise => {
                let t = 0.5 + 0.34 * cloud + 0.18 * noise(self.seed, u, v, 23, 29) + 0.24 * grit;
                (t + 0.37 * worn, t * (1. - worn), 0.28 + 0.42 * t)
            }
        };
        let [lo, hi] = self.dyes.unwrap_or([[0; 3], [255; 3]]);
        let color = std::array::from_fn(|i| {
            let l = f64::from(lo[i]);
            (l + (f64::from(hi[i]) - l) * tone.clamp(0., 1.)).round() as u8
        });
        crate::material::Sample {
            color,
            rough: (rough * 255.).round() as u8,
            metal: 255,
            emission: [0; 3],
            height,
        }
    }

    pub(crate) fn bake(self, small: bool, program: Option<&crate::design::Program>) -> Tile {
        let (w, h) = match self.motif {
            _ if small => (PREVIEW_SIDE, PREVIEW_SIDE),
            Motif::Wood => (512, 256),
            Motif::Stamp => (128, 128),
            _ => (256, 256),
        };
        let mut pixels = Vec::with_capacity(w * h);
        let mut heights = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let (u, v) = ((x as f64 + 0.5) / w as f64, (y as f64 + 0.5) / h as f64);
                let p = match program {
                    Some(program) => program.sample(u, v, self.seed, &[0.; 8]),
                    None => self.field(u, v),
                };
                pixels.push(Texel {
                    color: p.color,
                    rough: p.rough,
                    metal: p.metal,
                    emission: p.emission,
                    normal: [0; 3],
                });
                heights.push(p.height * f64::from(self.relief) / 100.);
            }
        }
        Tile::from_heights(w, h, pixels, heights)
    }
}
impl Tile {
    pub(crate) fn from_heights(
        w: usize,
        h: usize,
        mut pixels: Vec<Texel>,
        heights: Vec<f64>,
    ) -> Self {
        // Periodic central differences, including the first and last texel.
        for y in 0..h {
            for x in 0..w {
                let z = |i: usize, j: usize| heights[(j % h) * w + i % w];
                let dx = (z(x + w - 1, y) - z(x + 1, y)) * w as f64 / 128.;
                let dy = (z(x, y + h - 1) - z(x, y + 1)) * h as f64 / 128.;
                let scale = 127.5 / (1. + dx * dx + dy * dy).sqrt();
                pixels[y * w + x].normal = [dx, dy, 1.].map(|a| (127.5 + a * scale).round() as u8);
            }
        }
        Tile {
            width: w,
            height: h,
            pixels,
        }
    }
}

pub(crate) const PLANES: [[usize; 2]; 3] = [[1, 2], [0, 2], [0, 1]];
pub(crate) fn box_plane([a, b, c]: [Point; 3]) -> usize {
    use super::{cross, sub};
    let n = cross(sub(b, a), sub(c, a)).map(f64::abs);
    // Tied projections must choose the same UV seam on native
    // and WebAssembly even if a trigonometric result differs by ulps.
    let eps = n[2].max(n[0]).max(n[1]) * 1e-10;
    if n[2] + eps >= n[0].max(n[1]) {
        2
    } else {
        usize::from(n[1] > n[0] + eps)
    }
}
