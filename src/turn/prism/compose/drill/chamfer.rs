//! A rim is selected in cutter coordinates before any instance transforms.
//! The chamfer and the rolling fillet share the same clearance checks
//! and transverse wall sampler. Only the section between the trims differs.
use super::*;
use crate::design::BoreEnd;

impl Composite {
    // Protect both trim curves from smoothing, even where the local
    // dihedral drops below the material's crease angle.
    pub(crate) fn chamfer_edge(&self) -> Option<impl Fn(Point, Point) -> bool + '_> {
        let (b, rim) = self
            .bores
            .iter()
            .find_map(|b| Some((b, b.finish.filter(|r| !r.round)?)))?;
        let (k, w) = (rim.side, rim.size);
        let rim = move |p| {
            let r = norm(xy(local(b.frame, p)));
            let depth = b.heights(&self.bores[0], p)[k].abs();
            if (r - b.r).abs() < EPS && (depth - w).abs() < EPS {
                1
            } else if (r - b.r - w).abs() < EPS && depth < EPS {
                2
            } else {
                0
            }
        };
        Some(move |p, q| {
            let i = rim(p);
            i != 0 && i == rim(q)
        })
    }

    pub(crate) fn finish_bore(
        mut self,
        name: &str,
        end: BoreEnd,
        width: Length,
        round: bool,
    ) -> Result<Self> {
        let op = if round { "fillet" } else { "chamfer" };
        let bad =
            || format!("{name}: {op} needs a named perpendicular through drill in round stock");
        let mut matches = self
            .bores
            .iter()
            .enumerate()
            .filter(|(_, b)| b.name == name && b.role == WallRole::Passage);
        let (index, b) = matches.next().ok_or_else(bad)?;
        let wall = &self.bores[0];
        if matches.next().is_some()
            || b.trunk != Some(0)
            || dot3(wall.axis(), b.axis()).abs() > 1e-12
        {
            return Err(bad());
        }
        if width.nm() == 0 {
            return Ok(self);
        }
        let w = width
            .positive(if round {
                "fillet radius"
            } else {
                "chamfer width"
            })?
            .mm();
        let rim = Rim {
            side: match end {
                BoreEnd::Entry => 0,
                BoreEnd::Exit => 1,
            },
            size: w,
            round,
        };
        let delta = sub3(b.frame.origin, wall.frame.origin);
        let d = dot3(delta, wall.frame.axes[0]).abs();
        let level = dot3(delta, wall.axis());
        let reach = b.r + w;
        let limit = if round { wall.r - w } else { wall.r };
        if d + reach >= limit - EPS
            || level - reach <= wall.ends[0].z + EPS
            || level + reach >= wall.ends[1].z - EPS
        {
            return Err(format!("{name}: {op} reaches the edge of the round stock"));
        }
        // At the tightest pole, the rolling center's radius of
        // curvature must exceed the ball radius or the band folds.
        if round && (w / reach).hypot((d + reach) / limit) >= 1. - 1e-10 {
            return Err(format!(
                "{name}: fillet would pinch near the side of the stock"
            ));
        }
        let mouth = b.opening(wall, rim);
        for (i, other) in self.bores.iter().enumerate().skip(1) {
            if i == index {
                continue;
            }
            if magnitude(cross3(other.axis(), b.axis())) > 1e-12 {
                return Err(format!("{name}: keep adjacent drills parallel for a {op}"));
            }
            let offset = magnitude(cross3(
                sub3(mouth.frame.origin, other.frame.origin),
                b.axis(),
            ));
            let clearance = if other.role == WallRole::Barrel {
                other.r - offset
            } else {
                offset - other.r
            };
            if mouth.r >= clearance - EPS {
                return Err(format!("{name}: {op} reaches {}", other.name));
            }
        }
        self.volume -= if round {
            super::fillet::removed(wall.r, b.r, d, w)
        } else {
            removed(wall.r, b.r, d, w)
        };
        self.bores[index].finish = Some(rim);
        Ok(self)
    }
}

impl Bore {
    pub fn mouth(&self, wall: &Bore) -> Option<(usize, Self)> {
        let rim = self.finish?;
        Some((rim.side, self.opening(wall, rim)))
    }

    fn opening(&self, wall: &Bore, rim: Rim) -> Self {
        let mut wider = self.clone();
        wider.finish = None;
        wider.minor += rim.size;
        wider.r = wider.minor;
        if rim.round {
            // Project the rolling centers from R-f onto R. Only the
            // transverse coordinate scales. The axial height is unchanged.
            let n = wall.frame.axes[0];
            let d = dot3(sub3(self.frame.origin, wall.frame.origin), n);
            let stretch = rim.size / (wall.r - rim.size);
            wider.r *= 1. + stretch;
            wider.frame.origin = advance(self.frame.origin, n, d * stretch);
        }
        wider
    }
    pub(super) fn trim_depth(&self, k: usize, z: f64) -> f64 {
        match self.finish.filter(|r| r.side == k) {
            Some(r) if k == 0 => z + r.size,
            Some(r) => z - r.size,
            None => z,
        }
    }
}

// Integrate the wedge in polar sections about the drill. The axial
// boundary is linear between the two rims. Use its exact first moment.
fn removed(radius: f64, r: f64, d: f64, w: f64) -> f64 {
    let outer = r + w;
    let annulus = (overlap(radius, outer, d, 1., radius) - overlap(radius, r, d, 1., radius)) * 0.5;
    let band = |theta: f64| {
        let c = theta.cos();
        let depth = |rho: f64| ((radius - (d + rho * c)) * (radius + (d + rho * c))).sqrt();
        w / 6. * ((2. * r + outer) * (depth(r) - w) + (r + 2. * outer) * depth(outer))
    };
    let step = PI / 16.;
    annulus
        - 2. * (0..16)
            .map(|j| crate::turn::integrate(j as f64 * step, (j + 1) as f64 * step, band))
            .sum::<f64>()
}
