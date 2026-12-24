//! The same local color field feeds the software preview and vertex attributes.
use crate::design::{Color, Gradient, Point};

pub(crate) fn linear(c: u8) -> f64 {
    let s = c as f64 / 255.;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

pub(crate) struct Ramp {
    axis: usize,
    origin: f64,
    scale: f64,
    low: Point,
    high: Point,
    stops: [(f64, Point); 6],
    wave: [u8; 2],
    center: [f64; 2],
}
impl Ramp {
    pub fn new(g: Gradient, points: &[Point]) -> Self {
        let axis = g.axis;
        let (lo, hi) = points
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| {
                (a.min(p[axis]), b.max(p[axis]))
            });
        Self {
            axis,
            origin: lo,
            scale: if hi > lo { 1. / (hi - lo) } else { 0. },
            low: g.low.map(linear),
            high: g.high.map(linear),
            stops: g.stops.map(|(at, c)| (f64::from(at) / 100., c.map(linear))),
            wave: g.wave,
            center: if g.wave[0] == 0 {
                [0.; 2]
            } else {
                std::array::from_fn(|i| {
                    let j = (axis + 1 + i) % 3;
                    let (a, b) = points
                        .iter()
                        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| {
                            (a.min(p[j]), b.max(p[j]))
                        });
                    (a + b) * 0.5
                })
            },
        }
    }
    pub fn at(&self, p: Point) -> Point {
        let mut t = (p[self.axis] - self.origin) * self.scale;
        if self.wave[0] > 0 {
            let x = p[(self.axis + 1) % 3] - self.center[0];
            let y = p[(self.axis + 2) % 3] - self.center[1];
            if x != 0. || y != 0. {
                t -= (y.atan2(x) * f64::from(self.wave[0])).sin() * f64::from(self.wave[1]) / 100.;
            }
        }
        let t = t.clamp(0., 1.);
        let (mut left, mut a) = (0., self.low);
        let (mut right, mut b) = (1., self.high);
        for &(at, rgb) in &self.stops {
            if at == 0. {
                break;
            }
            if t <= at {
                right = at;
                b = rgb;
                break;
            }
            left = at;
            a = rgb;
        }
        let u = (t - left) / (right - left);
        std::array::from_fn(|i| a[i] + u * (b[i] - a[i]))
    }
}
pub(crate) fn srgb(rgb: Point) -> Color {
    fn encode(x: f64) -> u8 {
        let s = if x <= 0.0031308 {
            12.92 * x
        } else {
            1.055 * x.powf(1. / 2.4) - 0.055
        };
        (s * 255.).round() as u8
    }

    // Rounded sRGB is monotone. Reuse a byte only when both ends of
    // the interval agree. Keep the original calculation at transitions.
    const N: usize = 4096;
    static BYTES: std::sync::LazyLock<[u8; N + 1]> =
        std::sync::LazyLock::new(|| std::array::from_fn(|i| encode(i as f64 / N as f64)));
    let bytes = &*BYTES;
    rgb.map(|x| {
        let i = ((x * N as f64) as usize).min(N - 1);
        if bytes[i] == bytes[i + 1] {
            bytes[i]
        } else {
            encode(x)
        }
    })
}
