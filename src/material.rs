//! Straight-line field programs. Each instruction reads only earlier slots.
//! Keep a bounded stack per sample and no external resources or callbacks.
use crate::design::Color;
use crate::mesh::finish::{lattice, noise};
use std::f64::consts::TAU;

pub(crate) const LIMIT: usize = 96;
pub(crate) type Slot = u8;
pub(crate) type Rgb = [Slot; 3];

/// An immutable, checked program. Slot 0 is u, slot 1 is v.
#[derive(Debug, Default, Eq, PartialEq, Ord, PartialOrd)]
pub struct Program {
    /// Smallest important surface mark. Absent on fixed-size maps.
    pub(crate) detail: Option<crate::design::Length>,
    pub(crate) steps: Vec<Op>,
    pub(crate) spatial: bool,
    pub(crate) uses_uv: bool,
    pub(crate) color: Option<Rgb>,
    pub(crate) roughness: Option<Slot>,
    pub(crate) metallic: Option<Slot>,
    pub(crate) height: Option<Slot>,
    pub(crate) emission: Option<Rgb>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(crate) enum Field {
    Noise,
    Cells,
    Edge,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(crate) enum Op {
    Constant(u64),
    Attribute(u8),
    Noise3(Slot, Slot, Slot),
    Add(Slot, Slot),
    Sub(Slot, Slot),
    Mul(Slot, Slot),
    Div(Slot, Slot),
    Abs(Slot),
    Sqrt(Slot),
    Floor(Slot),
    Fract(Slot),
    Clamp(Slot),
    Sin(Slot),
    Cos(Slot),
    Atan2(Slot, Slot),
    Wave(Slot),
    Min(Slot, Slot),
    Max(Slot, Slot),
    Step(Slot, Slot),
    Mix(Slot, Slot, Slot),
    Ramp(Slot, Slot, Slot, bool),
    Sample(Field, Slot, Slot, u8),
}

fn ratio(n: f64, d: f64) -> f64 {
    if d == 0. {
        0.
    } else {
        n / d
    }
}
fn unit(x: f64) -> f64 {
    x.clamp(0., 1.)
}
fn nearest(seed: u16, u: f64, v: f64, n: i32, edge: bool) -> f64 {
    let x = u * f64::from(n);
    let y = v * f64::from(n);
    let mut first = 4.;
    let mut second = 4.;
    let (a, b) = (x.floor() as i32, y.floor() as i32);
    for j in b - 1..=b + 1 {
        for i in a - 1..=a + 1 {
            let dx = x - f64::from(i) - 0.5 - 0.31 * lattice(seed, i, j, n, n);
            let dy = y - f64::from(j) - 0.5 - 0.31 * lattice(seed.wrapping_add(37), i, j, n, n);
            let d = dx * dx + dy * dy;
            if d < first {
                second = first;
                first = d;
            } else if d < second {
                second = d;
            }
        }
    }
    unit(if edge {
        second.sqrt() - first.sqrt()
    } else {
        first.sqrt()
    })
}

// Sample adjacent planes of a seeded lattice in part-local space.
fn noise3(seed: u16, x: f64, y: f64, z: f64) -> f64 {
    let i = z.floor();
    let f = z - i;
    let plane = |j: u16| {
        noise(
            seed.wrapping_add(j.wrapping_mul(25173)),
            x / 65536.,
            y / 65536.,
            65536,
            65536,
        )
    };
    let a = plane(i as i32 as u16);
    let b = plane((i as i32 + 1) as u16);
    0.5 + 0.5 * (a + f * f * (3. - 2. * f) * (b - a))
}
pub(crate) const ATTRS: [&str; 8] = ["x", "y", "z", "nx", "ny", "nz", "cavity", "ridge"];

pub(crate) struct Sample {
    pub color: Color,
    pub rough: u8,
    pub metal: u8,
    pub height: f64,
    pub emission: Color,
}
impl Program {
    pub(crate) fn sample(&self, u: f64, v: f64, seed: u16, attributes: &[f64; 8]) -> Sample {
        use Op::*;
        let mut slots = [0.; LIMIT + 2];
        slots[0] = u;
        slots[1] = v;
        for (i, op) in self.steps.iter().enumerate() {
            let s = |a: Slot| slots[a as usize];
            let result = match *op {
                Constant(bits) => f64::from_bits(bits),
                Attribute(index) => attributes[index as usize],
                Noise3(a, b, c) => noise3(seed, s(a), s(b), s(c)),
                Add(a, b) => s(a) + s(b),
                Sub(a, b) => s(a) - s(b),
                Mul(a, b) => s(a) * s(b),
                Div(a, b) => ratio(s(a), s(b)),
                Abs(a) => s(a).abs(),
                Sqrt(a) => s(a).max(0.).sqrt(),
                Floor(a) => s(a).floor(),
                Fract(a) => s(a) - s(a).floor(),
                Clamp(a) => unit(s(a)),
                Sin(a) => s(a).sin(),
                Cos(a) => s(a).cos(),
                Atan2(a, b) => s(a).atan2(s(b)),
                Wave(a) => 0.5 - 0.5 * (TAU * s(a)).cos(),
                Min(a, b) => s(a).min(s(b)),
                Max(a, b) => s(a).max(s(b)),
                Step(a, b) => f64::from(s(b) >= s(a)),
                Mix(a, b, t) => s(a) + unit(s(t)) * (s(b) - s(a)),
                Ramp(lo, hi, t, smooth) => {
                    let x = unit(ratio(s(t) - s(lo), s(hi) - s(lo)));
                    if smooth {
                        x * x * (3. - 2. * x)
                    } else {
                        x
                    }
                }
                Sample(field, a, b, n) => {
                    let (x, y, n) = (s(a).rem_euclid(1.), s(b).rem_euclid(1.), i32::from(n));
                    match field {
                        Field::Noise => 0.5 + 0.5 * noise(seed, x, y, n, n),
                        _ => nearest(seed, x, y, n, field == Field::Edge),
                    }
                }
            };
            // Bounded finite inputs, protected division and nonnegative roots.
            slots[i + 2] = result.clamp(-1e6, 1e6);
        }
        let value = |i: Slot| unit(slots[i as usize]);
        let byte = |i| (255. * value(i)).round() as u8;
        self::Sample {
            color: self.color.map_or([255; 3], |rgb| rgb.map(byte)),
            rough: self.roughness.map_or(255, byte),
            metal: self.metallic.map_or(255, byte),
            height: self.height.map_or(0., value),
            emission: self.emission.map_or([0; 3], |rgb| rgb.map(byte)),
        }
    }
}
