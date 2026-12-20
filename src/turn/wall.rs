//! Named operations on the front of a straight hollow extrusion.
//! Both a flat face and a cylindrical face are graphs x = f(y).
//! Each opening has exactly one owner. Position never selects the owner.
use super::{integrate, Length, Pad, Result, Tube, PI};
use crate::design::{valid_name, Point};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Action {
    Grip([Length; 5]),
    Pad([Length; 4]),
    Hole([Length; 2]),
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Plan {
    pub width: Length,
    /// None for round stock. Width is the diameter in that case.
    pub depth: Option<Length>,
    pub height: Length,
    pub hollow: [Length; 2],
    pub features: BTreeMap<String, Action>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Skin {
    pub x: f64,
    pub radius: Option<f64>,
}
impl Skin {
    pub fn at(self, y: f64, z: f64) -> Point {
        [
            self.x
                + self
                    .radius
                    .map_or(0., |r| ((r - y) * (r + y)).max(0.).sqrt()),
            y,
            z,
        ]
    }
    // Integral of x from -y to y.
    fn area(self, y: f64) -> f64 {
        2. * self.x * y
            + self.radius.map_or(0., |r| {
                y * ((r - y) * (r + y)).sqrt() + r * r * (y / r).asin()
            })
    }
}
impl Pad {
    pub(crate) fn nose(self) -> Skin {
        Skin {
            x: self.x,
            radius: Some(self.r),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Hole {
    pub r: f64,
    pub z: f64,
}
impl Hole {
    fn volume(self, front: Skin, back: Skin) -> f64 {
        // Integrate over the circular tool after eliminating the X and Y axes.
        let f = |a: f64| {
            let y = self.r * a.cos();
            y * (front.area(y) - back.area(y))
        };
        2. * integrate(0., PI / 2., f)
    }
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Patch {
    Grip(Tube),
    Pad(Pad, Vec<Hole>),
    Hole(Hole),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    pub(crate) plan: Plan,
    pub(crate) skins: [Skin; 2],
    pub(crate) sides: Vec<Patch>,
    pub(crate) volume: f64,
    pub(crate) extent: f64,
}

pub const MAX_FEATURES: usize = 32;
const CLEAR: f64 = 0.001;
struct Span<'a> {
    name: &'a str,
    lo: f64,
    hi: f64,
}
fn separate(spans: &mut [Span], wall: &str) -> Result<()> {
    spans.sort_by(|a, b| a.lo.total_cmp(&b.lo));
    for pair in spans.windows(2) {
        let [a, b] = [&pair[0], &pair[1]];
        if b.lo - a.hi < CLEAR {
            return Err(format!(
                "{} and {} overlap or touch on {wall}. Keep at least {CLEAR} mm between openings",
                a.name, b.name
            ));
        }
    }
    Ok(())
}

pub(super) fn cavity(x: f64, y: f64, h: f64, hollow: [Length; 2]) -> Result<[f64; 2]> {
    let [w, b] = hollow.map(Length::mm);
    if w < CLEAR || b < CLEAR || x.min(y) - w < CLEAR || h - b < CLEAR {
        return Err("hollow requires a positive wall and base with room for the cavity".into());
    }
    Ok([w, b])
}
impl Plan {
    pub(crate) fn resolve(&self) -> Result<Resolved> {
        let x = self.width.positive("width")?.mm() / 2.;
        let flat = self.depth.is_some();
        let y = self.depth.unwrap_or(self.width).positive("depth")?.mm() / 2.;
        let h = self.height.positive("height")?.mm();
        let [w, b] = cavity(x, y, h, self.hollow)?;
        if self.features.len() > MAX_FEATURES {
            return Err(format!("up to {MAX_FEATURES} named wall operations"));
        }
        let skins = [x, x - w].map(|r| {
            if flat {
                Skin { x: r, radius: None }
            } else {
                Skin {
                    x: 0.,
                    radius: Some(r),
                }
            }
        });
        let area = |t: f64| {
            if flat {
                4. * (x - t) * (y - t)
            } else {
                PI * (x - t).powi(2)
            }
        };
        let mut volume = area(0.) * h - area(w) * (h - b);
        let mut extent = x;
        let mut sides = Vec::new();
        let mut roots = Vec::new();
        let mut cavity = Vec::new();
        let mut joins = Vec::new();
        let mut seats = BTreeMap::new();
        for (name, op) in &self.features {
            if !valid_name(name) && !matches!(op, Action::Hole(_)) {
                return Err(format!("invalid wall feature {name}"));
            }
            match *op {
                Action::Grip(args) => {
                    let t = Tube::arc(args, x, flat).map_err(|e| format!("{name}: {e}"))?;
                    let (lo, hi) = (t.z - t.rz - t.r, t.z + t.rz + t.r);
                    if t.x <= x - w + CLEAR || t.r >= y - CLEAR || lo < CLEAR || hi > h - CLEAR {
                        return Err(format!(
                            "{name} must end within the thickness and height of the wall"
                        ));
                    }
                    // Bound both contacts in the part of the arc at x <= wall.
                    let d = t.r / t.rx.min(t.rz);
                    let slope = (x - t.x) / (t.rx - d * t.rz);
                    if slope >= 1. {
                        return Err(format!("{name} needs a clear arc outside the wall"));
                    }
                    let gap = (t.rz - d * t.rx) * (1. - slope * slope).sqrt();
                    roots.extend([
                        Span {
                            name,
                            lo,
                            hi: t.z - gap,
                        },
                        Span {
                            name,
                            lo: t.z + gap,
                            hi,
                        },
                    ]);
                    joins.push(Span { name, lo, hi });
                    extent = extent.max(t.x + t.rx + t.r);
                    volume += t.volume();
                    sides.push(Patch::Grip(t));
                }
                Action::Pad(args) => {
                    let [end, z, a, height] = args.map(Length::mm);
                    let (r, lo, hi) = (a / 2., z - height / 2., z + height / 2.);
                    if r < CLEAR
                        || r >= y - CLEAR
                        || end < x + CLEAR
                        || height < CLEAR
                        || lo < CLEAR
                        || hi > h - CLEAR
                    {
                        return Err(format!("{name} needs a root inside the wall, positive projection and no vertical bore"));
                    }
                    roots.push(Span { name, lo, hi });
                    joins.push(Span { name, lo, hi });
                    let pad = Pad {
                        x: end,
                        wall: x,
                        r,
                        low: lo,
                        high: hi,
                        bore: 0.,
                    };
                    extent = extent.max(end + r);
                    volume += (2. * end * r + PI * r * r / 2. - skins[0].area(r)) * height;
                    seats.insert(name.as_str(), sides.len());
                    sides.push(Patch::Pad(pad, vec![]));
                }
                Action::Hole(_) => {}
            }
        }
        separate(&mut joins, "exterior projections")?;
        for (name, op) in &self.features {
            let Action::Hole([diameter, z]) = op else {
                continue;
            };
            let hole = Hole {
                r: diameter.mm() / 2.,
                z: z.mm(),
            };
            let (lo, hi) = (hole.z - hole.r, hole.z + hole.r);
            if hole.r < CLEAR || hole.r >= y - w - CLEAR || lo < b + CLEAR || hi > h - CLEAR {
                return Err(format!(
                    "{name} must open into the cavity with {CLEAR} mm clearance"
                ));
            }
            let front = if let Some((target, key)) = name.split_once('.') {
                let i = *seats
                    .get(target)
                    .ok_or_else(|| format!("{name} needs a named pad {target}"))?;
                let Patch::Pad(pad, holes) = &mut sides[i] else {
                    unreachable!()
                };
                if !valid_name(key)
                    || hole.r >= pad.r - CLEAR
                    || lo < pad.low + CLEAR
                    || hi > pad.high - CLEAR
                {
                    return Err(format!("{name} must stay inside pad {target}"));
                }
                holes.push(hole);
                pad.nose()
            } else {
                if !valid_name(name) {
                    return Err(format!("invalid wall cut {name}"));
                }
                roots.push(Span { name, lo, hi });
                sides.push(Patch::Hole(hole));
                skins[0]
            };
            cavity.push(Span { name, lo, hi });
            volume -= hole.volume(front, skins[1]);
        }
        separate(&mut roots, "outer wall")?;
        separate(&mut cavity, "cavity")?;
        Ok(Resolved {
            plan: self.clone(),
            skins,
            sides,
            volume,
            extent,
        })
    }
}

impl Resolved {
    pub fn plan(&self) -> &Plan {
        &self.plan
    }
    pub(crate) fn section(&self, inside: bool) -> (f64, f64, Option<f64>) {
        let [wall, base] = self.plan.hollow.map(Length::mm);
        let offset = if inside { wall } else { 0. };
        (
            if inside { base } else { 0. },
            self.plan.width.mm() / 2. - offset,
            self.plan.depth.map(|d| d.mm() - 2. * offset),
        )
    }
}
